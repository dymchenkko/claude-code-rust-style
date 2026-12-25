//! Snapshot persistence for [`Store`]: the file format, saving and loading.
//!
//! # File format
//!
//! A snapshot is a little-endian binary file:
//!
//! ```text
//! magic      8 bytes   b"KVLITE\0\0"
//! version    u32       currently 1
//! count      u64       number of records that follow
//! record*    count times:
//!   kind     u8        0 = never expires, 1 = has a TTL
//!   ttl_ms   u64       remaining milliseconds (present only if kind == 1)
//!   key_len  u64       followed by key_len bytes of UTF-8
//!   val_len  u64       followed by val_len raw bytes
//! checksum   u32       CRC-32 (IEEE) of every preceding byte
//! ```
//!
//! Keys and values are length-prefixed, so they may contain any characters or
//! bytes. TTLs are stored relative to the moment of saving, which makes a
//! snapshot independent of the clock that produced it.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::collections::HashMap;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use super::{Entry, Store};
use crate::clock::Clock;

/// Identifies a kvlite snapshot. Changing it makes every existing file unreadable.
const MAGIC: [u8; 8] = *b"KVLITE\0\0";

/// The only format version this build reads and writes.
///
/// Bump it whenever the record layout changes, so older builds report
/// [`PersistError::is_unsupported_version`] instead of misreading the file.
const VERSION: u32 = 1;

const KIND_PERMANENT: u8 = 0;
const KIND_TTL: u8 = 1;

/// Upper bound on the map capacity reserved up front from a file's record count.
///
/// The count is untrusted until the checksum is verified, so a corrupted count
/// must not trigger a huge allocation. Larger files still load; the map just
/// grows as records arrive.
const MAX_PREALLOCATED_ENTRIES: usize = 4096;

impl<C: Clock> Store<C> {
    /// Saves all live keys and their remaining TTLs to the file at `path`.
    ///
    /// The snapshot is written to a sibling temporary file (`path` with
    /// `.tmp` appended), flushed to disk, and then renamed over `path`. If
    /// saving fails, an existing file at `path` is left untouched. Concurrent
    /// saves to the same `path` are not supported.
    ///
    /// Expired keys are not written. Remaining TTLs are measured at a single
    /// instant, so all keys age consistently.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use kvlite::Store;
    /// use kvlite::clock::SystemClock;
    ///
    /// let mut store = Store::new(SystemClock);
    /// store.set("user:1", b"alice".to_vec());
    /// store.save("kv.snapshot")?;
    ///
    /// let restored = Store::load("kv.snapshot", SystemClock)?;
    /// assert_eq!(restored.get("user:1"), Some(b"alice".to_vec()));
    /// # Ok::<(), kvlite::PersistError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error for which [`PersistError::is_not_found`] is true if
    /// the parent directory of `path` does not exist, and
    /// [`PersistError::is_io`] for any other I/O failure.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), PersistError> {
        let path = path.as_ref();
        let tmp = tmp_path(path);
        let result = self.save_via(&tmp, path);
        if result.is_err() {
            // Best effort: the temporary file is garbage now, and a failure to
            // remove it should not mask the original error.
            let _ = fs::remove_file(&tmp);
        }
        result.map_err(|e| e.with_path(path))
    }

    fn save_via(&self, tmp: &Path, path: &Path) -> Result<(), PersistError> {
        let file = File::create(tmp)?;
        let mut writer = BufWriter::new(file);
        self.write_to(&mut writer)?;
        let file = writer
            .into_inner()
            .map_err(io::IntoInnerError::into_error)?;
        file.sync_all()?;
        fs::rename(tmp, path)?;
        Ok(())
    }

    /// Writes a snapshot of all live keys to `writer`.
    ///
    /// This is the I/O-agnostic core of [`save`](Self::save). It issues many
    /// small writes, so wrap unbuffered writers in a [`BufWriter`].
    ///
    /// # Errors
    ///
    /// Returns an error for which [`PersistError::is_io`] is true if `writer`
    /// fails.
    pub fn write_to(&self, writer: impl Write) -> Result<(), PersistError> {
        let now = self.clock.now_millis();
        let live: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, e)| e.is_live(now))
            .collect();

        let mut w = CrcWriter::new(writer);
        w.write_all(&MAGIC)?;
        w.write_all(&VERSION.to_le_bytes())?;
        w.write_all(&len_u64(live.len()).to_le_bytes())?;
        for (key, entry) in live {
            match entry.expires_at {
                None => w.write_all(&[KIND_PERMANENT])?,
                Some(deadline) => {
                    // `is_live` guarantees `now < deadline`, so this is >= 1.
                    w.write_all(&[KIND_TTL])?;
                    w.write_all(&(deadline - now).to_le_bytes())?;
                }
            }
            w.write_all(&len_u64(key.len()).to_le_bytes())?;
            w.write_all(key.as_bytes())?;
            w.write_all(&len_u64(entry.value.len()).to_le_bytes())?;
            w.write_all(&entry.value)?;
        }
        let checksum = w.crc.finish();
        let mut writer = w.inner;
        writer.write_all(&checksum.to_le_bytes())?;
        writer.flush()?;
        Ok(())
    }

    /// Loads a store from the snapshot file at `path`, reading time from `clock`.
    ///
    /// Each key's remaining TTL restarts from the moment of loading: a key
    /// saved with 10 seconds left expires 10 seconds after this call,
    /// according to `clock`.
    ///
    /// # Errors
    ///
    /// The returned [`PersistError`] distinguishes these cases:
    ///
    /// - [`is_not_found`](PersistError::is_not_found): no file at `path`.
    /// - [`is_io`](PersistError::is_io): any other I/O failure.
    /// - [`is_truncated`](PersistError::is_truncated): the file ends early.
    /// - [`is_corrupted`](PersistError::is_corrupted): the file is not a
    ///   kvlite snapshot, fails its checksum, or is otherwise malformed.
    /// - [`is_unsupported_version`](PersistError::is_unsupported_version):
    ///   the file was written in a format version this build cannot read.
    ///
    /// Corruption that hits a length field may surface as truncation instead.
    pub fn load(path: impl AsRef<Path>, clock: C) -> Result<Self, PersistError> {
        let path = path.as_ref();
        File::open(path)
            .map_err(PersistError::from)
            .and_then(|file| Self::read_from(BufReader::new(file), clock))
            .map_err(|e| e.with_path(path))
    }

    /// Reads a store from a snapshot produced by [`write_to`](Self::write_to).
    ///
    /// This is the I/O-agnostic core of [`load`](Self::load). `reader` must
    /// end exactly where the snapshot does; trailing bytes are reported as
    /// corruption. Wrap unbuffered readers in a [`BufReader`].
    ///
    /// # Errors
    ///
    /// As for [`load`](Self::load), except that
    /// [`is_not_found`](PersistError::is_not_found) only occurs if `reader`
    /// itself reports [`io::ErrorKind::NotFound`].
    pub fn read_from(reader: impl Read, clock: C) -> Result<Self, PersistError> {
        let mut r = CrcReader::new(reader);

        let mut magic = [0; MAGIC.len()];
        r.read_exact(&mut magic)?;
        if magic != MAGIC {
            return Err(PersistError::corrupted("not a kvlite snapshot"));
        }
        let version = read_u32(&mut r)?;
        if version != VERSION {
            return Err(PersistError::new(ErrorKind::UnsupportedVersion(version)));
        }

        let count = read_u64(&mut r)?;
        let capacity = usize::try_from(count).map_or(MAX_PREALLOCATED_ENTRIES, |c| {
            c.min(MAX_PREALLOCATED_ENTRIES)
        });
        let mut records = Vec::with_capacity(capacity);
        for _ in 0..count {
            let mut kind = [0];
            r.read_exact(&mut kind)?;
            let ttl = match kind[0] {
                KIND_PERMANENT => None,
                KIND_TTL => Some(read_u64(&mut r)?),
                _ => return Err(PersistError::corrupted("unknown record kind")),
            };
            let key = read_bytes(&mut r)?;
            let value = read_bytes(&mut r)?;
            records.push((key, ttl, value));
        }

        let expected = r.crc.finish();
        let mut reader = r.inner;
        let mut stored = [0; 4];
        reader.read_exact(&mut stored)?;
        if u32::from_le_bytes(stored) != expected {
            return Err(PersistError::corrupted("checksum mismatch"));
        }
        if reader.read(&mut [0])? != 0 {
            return Err(PersistError::corrupted("unexpected data after checksum"));
        }

        // Only build the store once the whole file has been validated.
        let now = clock.now_millis();
        let mut entries = HashMap::with_capacity(records.len());
        for (key, ttl, value) in records {
            let key = String::from_utf8(key)
                .map_err(|_| PersistError::corrupted("key is not valid UTF-8"))?;
            let expires_at = ttl.map(|ms| now.saturating_add(ms));
            if entries.insert(key, Entry { value, expires_at }).is_some() {
                return Err(PersistError::corrupted("duplicate key"));
            }
        }
        Ok(Self { clock, entries })
    }
}

/// Returns `path` with `.tmp` appended to its file name.
fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".tmp");
    PathBuf::from(name)
}

fn len_u64(len: usize) -> u64 {
    u64::try_from(len).expect("in-memory lengths fit in u64 on all supported targets")
}

fn read_u32(r: &mut impl Read) -> Result<u32, PersistError> {
    let mut buf = [0; 4];
    r.read_exact(&mut buf)?;
    Ok(u32::from_le_bytes(buf))
}

fn read_u64(r: &mut impl Read) -> Result<u64, PersistError> {
    let mut buf = [0; 8];
    r.read_exact(&mut buf)?;
    Ok(u64::from_le_bytes(buf))
}

/// Reads a `u64` length prefix and that many bytes.
///
/// Reads through `take` rather than allocating `len` bytes up front, so a
/// corrupted length cannot cause a huge allocation; it surfaces as truncation.
fn read_bytes(r: &mut impl Read) -> Result<Vec<u8>, PersistError> {
    let len = read_u64(r)?;
    let mut buf = Vec::new();
    r.take(len).read_to_end(&mut buf)?;
    if len_u64(buf.len()) == len {
        Ok(buf)
    } else {
        Err(PersistError::new(ErrorKind::Truncated))
    }
}

/// Reasons a snapshot could not be saved or loaded.
///
/// Inspect the cause with the `is_*` methods. Exactly one of them returns
/// `true` for any given error.
#[derive(Debug)]
pub struct PersistError {
    kind: ErrorKind,
    path: Option<PathBuf>,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum ErrorKind {
    NotFound(io::Error),
    Io(io::Error),
    Truncated,
    Corrupted(&'static str),
    UnsupportedVersion(u32),
}

impl PersistError {
    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            path: None,
            backtrace: Backtrace::capture(),
        }
    }

    fn corrupted(reason: &'static str) -> Self {
        Self::new(ErrorKind::Corrupted(reason))
    }

    fn with_path(mut self, path: &Path) -> Self {
        self.path = Some(path.to_owned());
        self
    }

    /// Returns `true` if the file (or, when saving, its directory) does not exist.
    pub fn is_not_found(&self) -> bool {
        matches!(self.kind, ErrorKind::NotFound(_))
    }

    /// Returns `true` for I/O failures other than [not found](Self::is_not_found).
    pub fn is_io(&self) -> bool {
        matches!(self.kind, ErrorKind::Io(_))
    }

    /// Returns `true` if the snapshot ended before all its data was read.
    pub fn is_truncated(&self) -> bool {
        matches!(self.kind, ErrorKind::Truncated)
    }

    /// Returns `true` if the snapshot is malformed or fails its checksum.
    pub fn is_corrupted(&self) -> bool {
        matches!(self.kind, ErrorKind::Corrupted(_))
    }

    /// Returns `true` if the snapshot uses a format version this build cannot read.
    pub fn is_unsupported_version(&self) -> bool {
        matches!(self.kind, ErrorKind::UnsupportedVersion(_))
    }

    /// Returns the file path involved, if the error came from [`Store::save`] or [`Store::load`].
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

impl fmt::Display for PersistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::NotFound(_) => f.write_str("snapshot file not found")?,
            ErrorKind::Io(_) => f.write_str("I/O error while accessing snapshot")?,
            ErrorKind::Truncated => f.write_str("snapshot is truncated")?,
            ErrorKind::Corrupted(reason) => write!(f, "snapshot is corrupted: {reason}")?,
            ErrorKind::UnsupportedVersion(v) => {
                write!(
                    f,
                    "snapshot format version {v} is not supported (expected {VERSION})"
                )?;
            }
        }
        if let Some(path) = &self.path {
            write!(f, " ({})", path.display())?;
        }
        if let ErrorKind::NotFound(e) | ErrorKind::Io(e) = &self.kind {
            write!(f, ": {e}")?;
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for PersistError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            ErrorKind::NotFound(e) | ErrorKind::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for PersistError {
    fn from(e: io::Error) -> Self {
        let kind = match e.kind() {
            io::ErrorKind::NotFound => ErrorKind::NotFound(e),
            // Every read in this module expects more data; hitting EOF means the file is short.
            io::ErrorKind::UnexpectedEof => ErrorKind::Truncated,
            _ => ErrorKind::Io(e),
        };
        Self::new(kind)
    }
}

/// CRC-32 with the IEEE polynomial (as used by zlib, PNG and Ethernet).
#[derive(Debug, Clone, Copy)]
struct Crc32(u32);

/// Byte-indexed lookup table for [`Crc32`], computed at compile time.
const CRC_TABLE: [u32; 256] = {
    // Reflected form of the IEEE 802.3 polynomial 0x04C11DB7.
    const POLY: u32 = 0xEDB8_8320;
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        #[expect(clippy::cast_possible_truncation, reason = "i < 256")]
        let mut c = i as u32;
        let mut bit = 0;
        while bit < 8 {
            c = if c & 1 == 0 { c >> 1 } else { POLY ^ (c >> 1) };
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

impl Crc32 {
    fn new() -> Self {
        Self(!0)
    }

    fn update(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = CRC_TABLE[usize::from(self.0.to_le_bytes()[0] ^ b)] ^ (self.0 >> 8);
        }
    }

    fn finish(self) -> u32 {
        !self.0
    }
}

/// A writer that checksums everything written through it.
struct CrcWriter<W> {
    inner: W,
    crc: Crc32,
}

impl<W: Write> CrcWriter<W> {
    fn new(inner: W) -> Self {
        Self {
            inner,
            crc: Crc32::new(),
        }
    }
}

impl<W: Write> Write for CrcWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.crc.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// A reader that checksums everything read through it.
struct CrcReader<R> {
    inner: R,
    crc: Crc32,
}

impl<R: Read> CrcReader<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            crc: Crc32::new(),
        }
    }
}

impl<R: Read> Read for CrcReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.crc.update(&buf[..n]);
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::Crc32;

    #[test]
    fn crc32_matches_reference_check_value() {
        // The standard CRC-32/ISO-HDLC check value for the ASCII digits 1-9.
        let mut crc = Crc32::new();
        crc.update(b"123456789");
        assert_eq!(crc.finish(), 0xCBF4_3926);
    }

    #[test]
    fn crc32_is_independent_of_chunking() {
        let mut whole = Crc32::new();
        whole.update(b"hello world");
        let mut parts = Crc32::new();
        parts.update(b"hello");
        parts.update(b" world");
        assert_eq!(whole.finish(), parts.finish());
    }
}
