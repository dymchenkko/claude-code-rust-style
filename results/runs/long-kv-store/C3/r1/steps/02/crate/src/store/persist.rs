//! Saving a [`Store`] to, and loading it from, a file.
//!
//! # File format
//!
//! All integers are little-endian.
//!
//! ```text
//! magic     4 bytes   b"KVLT"
//! version   u8        1
//! count     u64       number of entries
//! entries   count x:
//!     key_len    u64
//!     key        key_len bytes, UTF-8
//!     value_len  u64
//!     value      value_len bytes
//!     has_ttl    u8      0 = never expires, 1 = expires
//!     ttl        u64     remaining milliseconds (present only if has_ttl == 1)
//! checksum  u64       FNV-1a 64 of every preceding byte
//! ```
//!
//! Only live entries are written, and the TTL stored is the time remaining at
//! the moment of saving, so a file is independent of the clock that wrote it.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::collections::HashMap;
use std::collections::hash_map;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use super::{Entry, Store};
use crate::clock::Clock;

/// Identifies a kvlite file.
const MAGIC: [u8; 4] = *b"KVLT";

/// Format version. Must be bumped whenever the layout changes; files with a
/// different version are rejected as corrupted.
const VERSION: u8 = 1;

/// Flag bytes marking whether an entry carries a TTL.
const NO_TTL: u8 = 0;
const HAS_TTL: u8 = 1;

impl<C: Clock> Store<C> {
    /// Writes all live keys, their values, and their remaining TTLs to `path`.
    ///
    /// Expired entries are skipped. The file is first written to a temporary
    /// sibling (`path` with `.tmp` appended), flushed to disk, and then renamed
    /// over `path`, so an existing file at `path` is never left half-written.
    /// Concurrent saves to the same `path` are not supported.
    ///
    /// # Errors
    ///
    /// Returns a [`PersistError`] for which
    /// [`is_not_found`](PersistError::is_not_found) is true if the parent
    /// directory of `path` does not exist, or [`is_io`](PersistError::is_io)
    /// for any other I/O failure.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), PersistError> {
        let path = path.as_ref();
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);

        let result = self.write_to(&tmp).and_then(|()| fs::rename(&tmp, path));
        if result.is_err() {
            // Best effort: the original error is what matters to the caller.
            let _ = fs::remove_file(&tmp);
        }
        result.map_err(|e| PersistError::io(path, e))
    }

    fn write_to(&self, tmp: &Path) -> io::Result<()> {
        let now = self.clock.now_millis();
        let live: Vec<_> = self.entries.iter().filter(|(_, e)| e.is_live(now)).collect();

        let mut out = HashingWriter::new(BufWriter::new(File::create(tmp)?));
        out.write_all(&MAGIC)?;
        out.write_all(&[VERSION])?;
        out.write_all(&len_u64(live.len()).to_le_bytes())?;
        for (key, entry) in live {
            write_bytes(&mut out, key.as_bytes())?;
            write_bytes(&mut out, &entry.value)?;
            match entry.expires_at {
                None => out.write_all(&[NO_TTL])?,
                Some(at) => {
                    out.write_all(&[HAS_TTL])?;
                    // Live entries have `at > now`, so this cannot underflow.
                    out.write_all(&(at - now).to_le_bytes())?;
                }
            }
        }
        let checksum = out.hash;
        let mut inner = out.inner;
        inner.write_all(&checksum.to_le_bytes())?;
        let file = inner.into_inner().map_err(io::IntoInnerError::into_error)?;
        file.sync_all()
    }

    /// Reads a store previously written by [`save`](Self::save), using `clock`.
    ///
    /// Each TTL is measured from the moment of loading: a key saved with ten
    /// seconds remaining expires ten seconds after `load` returns (according
    /// to `clock`).
    ///
    /// # Errors
    ///
    /// Returns a [`PersistError`] that reports, via its `is_*` methods, which
    /// of these happened:
    ///
    /// - [`is_not_found`](PersistError::is_not_found): `path` does not exist.
    /// - [`is_io`](PersistError::is_io): any other I/O failure, e.g. missing
    ///   permissions or `path` being a directory.
    /// - [`is_truncated`](PersistError::is_truncated): the file ends before
    ///   all the data it declares (including the checksum).
    /// - [`is_corrupted`](PersistError::is_corrupted): the file is complete
    ///   but invalid, e.g. not a kvlite file, an unsupported version, a
    ///   checksum mismatch, a non-UTF-8 key, or trailing data.
    pub fn load(path: impl AsRef<Path>, clock: C) -> Result<Self, PersistError> {
        let path = path.as_ref();
        let file = File::open(path).map_err(|e| PersistError::io(path, e))?;
        let entries = read_entries(BufReader::new(file), clock.now_millis()).map_err(|e| e.at(path))?;
        Ok(Self { clock, entries })
    }
}

fn read_entries(reader: impl Read, now: u64) -> Result<HashMap<String, Entry>, PersistError> {
    let mut input = HashingReader::new(reader);

    if read_array::<4>(&mut input)? != MAGIC {
        return Err(PersistError::corrupted("not a kvlite file"));
    }
    if read_array::<1>(&mut input)?[0] != VERSION {
        return Err(PersistError::corrupted("unsupported format version"));
    }

    let count = read_u64(&mut input)?;
    // Don't trust `count` for preallocation: a corrupted value could be huge.
    let mut entries = HashMap::new();
    for _ in 0..count {
        let key = String::from_utf8(read_bytes(&mut input)?)
            .map_err(|_| PersistError::corrupted("key is not valid UTF-8"))?;
        let value = read_bytes(&mut input)?;
        let expires_at = match read_array::<1>(&mut input)?[0] {
            NO_TTL => None,
            HAS_TTL => Some(now.saturating_add(read_u64(&mut input)?)),
            _ => return Err(PersistError::corrupted("invalid TTL flag")),
        };
        match entries.entry(key) {
            hash_map::Entry::Occupied(_) => return Err(PersistError::corrupted("duplicate key")),
            hash_map::Entry::Vacant(slot) => {
                slot.insert(Entry { value, expires_at });
            }
        }
    }

    let expected = input.hash;
    let mut reader = input.inner;
    if u64::from_le_bytes(read_array::<8>(&mut reader)?) != expected {
        return Err(PersistError::corrupted("checksum mismatch"));
    }
    let mut extra = [0u8; 1];
    if reader.read(&mut extra).map_err(PersistError::io_unknown_path)? != 0 {
        return Err(PersistError::corrupted("unexpected data after checksum"));
    }

    entries.shrink_to_fit();
    Ok(entries)
}

fn len_u64(len: usize) -> u64 {
    u64::try_from(len).expect("usize lengths fit in u64 on all supported platforms")
}

fn write_bytes(out: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    out.write_all(&len_u64(bytes.len()).to_le_bytes())?;
    out.write_all(bytes)
}

fn read_array<const N: usize>(input: &mut impl Read) -> Result<[u8; N], PersistError> {
    let mut buf = [0u8; N];
    input.read_exact(&mut buf).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            PersistError::truncated()
        } else {
            PersistError::io_unknown_path(e)
        }
    })?;
    Ok(buf)
}

fn read_u64(input: &mut impl Read) -> Result<u64, PersistError> {
    read_array::<8>(input).map(u64::from_le_bytes)
}

/// Reads a length-prefixed byte string.
///
/// Reads incrementally rather than allocating `len` bytes up front, so a
/// corrupted length cannot trigger a huge allocation; it just runs into EOF.
fn read_bytes(input: &mut impl Read) -> Result<Vec<u8>, PersistError> {
    let len = read_u64(input)?;
    let mut buf = Vec::new();
    input.take(len).read_to_end(&mut buf).map_err(PersistError::io_unknown_path)?;
    if len_u64(buf.len()) != len {
        return Err(PersistError::truncated());
    }
    Ok(buf)
}

/// FNV-1a 64-bit offset basis and prime, from the FNV specification
/// (<http://www.isthe.com/chongo/tech/comp/fnv/>). Changing them changes the
/// file format.
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv1a(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// Passes writes through while hashing every byte written.
struct HashingWriter<W> {
    inner: W,
    hash: u64,
}

impl<W> HashingWriter<W> {
    fn new(inner: W) -> Self {
        Self { inner, hash: FNV_OFFSET }
    }
}

impl<W: Write> Write for HashingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hash = fnv1a(self.hash, &buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Passes reads through while hashing every byte read.
struct HashingReader<R> {
    inner: R,
    hash: u64,
}

impl<R> HashingReader<R> {
    fn new(inner: R) -> Self {
        Self { inner, hash: FNV_OFFSET }
    }
}

impl<R: Read> Read for HashingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.hash = fnv1a(self.hash, &buf[..n]);
        Ok(n)
    }
}

/// An error from [`Store::save`] or [`Store::load`].
///
/// Use the `is_*` methods to find out what went wrong; exactly one of them
/// returns `true`.
#[derive(Debug)]
pub struct PersistError {
    kind: ErrorKind,
    path: PathBuf,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum ErrorKind {
    NotFound(io::Error),
    Io(io::Error),
    Truncated,
    Corrupted(&'static str),
}

impl PersistError {
    fn new(kind: ErrorKind) -> Self {
        Self { kind, path: PathBuf::new(), backtrace: Backtrace::capture() }
    }

    fn io(path: &Path, e: io::Error) -> Self {
        Self::io_unknown_path(e).at(path)
    }

    /// Creates an I/O error whose path is filled in later via [`Self::at`].
    fn io_unknown_path(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::NotFound {
            Self::new(ErrorKind::NotFound(e))
        } else {
            Self::new(ErrorKind::Io(e))
        }
    }

    fn truncated() -> Self {
        Self::new(ErrorKind::Truncated)
    }

    fn corrupted(reason: &'static str) -> Self {
        Self::new(ErrorKind::Corrupted(reason))
    }

    fn at(mut self, path: &Path) -> Self {
        path.clone_into(&mut self.path);
        self
    }

    /// Returns `true` if the file (or, when saving, its directory) does not exist.
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        matches!(self.kind, ErrorKind::NotFound(_))
    }

    /// Returns `true` for I/O failures other than [not found](Self::is_not_found).
    #[must_use]
    pub fn is_io(&self) -> bool {
        matches!(self.kind, ErrorKind::Io(_))
    }

    /// Returns `true` if the file ended before all of its declared contents.
    #[must_use]
    pub fn is_truncated(&self) -> bool {
        matches!(self.kind, ErrorKind::Truncated)
    }

    /// Returns `true` if the file is complete but its contents are invalid.
    #[must_use]
    pub fn is_corrupted(&self) -> bool {
        matches!(self.kind, ErrorKind::Corrupted(_))
    }

    /// Returns the path of the file being saved or loaded.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the underlying I/O error, if this error was caused by one.
    #[must_use]
    pub fn io_error(&self) -> Option<&io::Error> {
        match &self.kind {
            ErrorKind::NotFound(e) | ErrorKind::Io(e) => Some(e),
            ErrorKind::Truncated | ErrorKind::Corrupted(_) => None,
        }
    }
}

impl fmt::Display for PersistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path.display();
        match &self.kind {
            ErrorKind::NotFound(e) | ErrorKind::Io(e) => write!(f, "I/O error on {path}: {e}")?,
            ErrorKind::Truncated => write!(f, "store file {path} is truncated")?,
            ErrorKind::Corrupted(reason) => write!(f, "store file {path} is corrupted: {reason}")?,
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for PersistError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.io_error().map(|e| e as _)
    }
}
