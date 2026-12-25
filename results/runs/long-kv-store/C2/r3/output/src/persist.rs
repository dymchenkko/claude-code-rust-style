//! Saving a [`Store`] to a file and loading it back.
//!
//! # File format (version 1)
//!
//! All integers are little-endian.
//!
//! ```text
//! header (36 bytes):
//!   magic        [u8; 8]  b"KVLITE\r\n"
//!   version      u32      1
//!   body_len     u64      length of the body in bytes
//!   body_hash    u64      FNV-1a 64 of the body
//!   header_hash  u64      FNV-1a 64 of the preceding 28 header bytes
//! body:
//!   count        u64      number of entries
//!   entry * count:
//!     key_len    u64
//!     key        [u8; key_len]    UTF-8
//!     value_len  u64
//!     value      [u8; value_len]  arbitrary bytes
//!     ttl_tag    u8               0 = never expires, 1 = expires
//!     ttl_ms     u64              remaining milliseconds; present only if ttl_tag == 1
//! ```
//!
//! Keys and values are length-prefixed, so any characters and bytes are allowed.
//! The two hashes detect accidental corruption; they are not a defence against
//! deliberate tampering.

use std::backtrace::Backtrace;
use std::collections::HashMap;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::clock::Clock;
use crate::store::{Entry, Store};

const MAGIC: [u8; 8] = *b"KVLITE\r\n";
const VERSION: u32 = 1;
const HEADER_LEN: usize = 36;
const HASHED_HEADER_LEN: usize = 28;

const TTL_NONE: u8 = 0;
const TTL_SOME: u8 = 1;

impl<C: Clock> Store<C> {
    /// Writes every live key, its value, and its remaining time-to-live to `path`.
    ///
    /// Expired entries are not written. The file is written to a temporary
    /// file next to `path`, flushed to disk, and then renamed over `path`. If
    /// saving fails, the file already at `path` (if any) is left unchanged.
    ///
    /// # Errors
    ///
    /// Returns a [`SaveError`] if the file cannot be created, written, synced,
    /// or renamed.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), SaveError> {
        write_encoded(path.as_ref(), &self.encode())
    }

    /// Reads a file written by [`save`](Self::save) into a new store that uses `clock`.
    ///
    /// Remaining time-to-live is measured from the moment of loading: a key
    /// saved with 10 seconds left expires 10 seconds after `load` returns.
    ///
    /// # Errors
    ///
    /// Returns a [`LoadError`]; use its `is_*` methods to tell apart a missing
    /// file, another I/O error, a truncated file, a corrupted file, and a file
    /// written by an unsupported version of this format.
    pub fn load(path: impl AsRef<Path>, clock: C) -> Result<Self, LoadError> {
        let path = path.as_ref();
        let bytes = fs::read(path).map_err(|e| {
            let kind = if e.kind() == io::ErrorKind::NotFound {
                LoadErrorKind::NotFound(e)
            } else {
                LoadErrorKind::Io(e)
            };
            LoadError::new(path, kind)
        })?;
        let now = clock.now_millis();
        let entries = decode(&bytes, now).map_err(|kind| LoadError::new(path, kind))?;
        Ok(Self { clock, entries })
    }

    /// Serializes the live entries; the result can be written with [`write_encoded`].
    pub(crate) fn encode(&self) -> Vec<u8> {
        let now = self.clock.now_millis();
        let live: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, e)| e.is_live(now))
            .collect();

        let mut body = Vec::new();
        put_u64(&mut body, live.len() as u64);
        for (key, entry) in live {
            put_u64(&mut body, key.len() as u64);
            body.extend_from_slice(key.as_bytes());
            put_u64(&mut body, entry.value.len() as u64);
            body.extend_from_slice(&entry.value);
            match entry.expires_at {
                None => body.push(TTL_NONE),
                Some(at) => {
                    body.push(TTL_SOME);
                    // Live entries satisfy `now < at`, so this is at least 1.
                    put_u64(&mut body, at - now);
                }
            }
        }

        let mut out = Vec::with_capacity(HEADER_LEN + body.len());
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        put_u64(&mut out, body.len() as u64);
        put_u64(&mut out, fnv1a(&body));
        let header_hash = fnv1a(&out);
        put_u64(&mut out, header_hash);
        out.extend_from_slice(&body);
        out
    }
}

fn decode(bytes: &[u8], now: u64) -> Result<HashMap<String, Entry>, LoadErrorKind> {
    if bytes.len() < MAGIC.len() {
        return Err(if MAGIC.starts_with(bytes) {
            LoadErrorKind::Truncated
        } else {
            LoadErrorKind::Corrupted("not a kvlite file")
        });
    }
    if bytes[..MAGIC.len()] != MAGIC {
        return Err(LoadErrorKind::Corrupted("not a kvlite file"));
    }
    if bytes.len() < HEADER_LEN {
        return Err(LoadErrorKind::Truncated);
    }

    let (header, body) = bytes.split_at(HEADER_LEN);
    let mut h = Reader::new(&header[MAGIC.len()..]);
    let version = h.u32()?;
    let body_len = h.u64()?;
    let body_hash = h.u64()?;
    let header_hash = h.u64()?;

    if fnv1a(&header[..HASHED_HEADER_LEN]) != header_hash {
        return Err(LoadErrorKind::Corrupted("header checksum mismatch"));
    }
    if version != VERSION {
        return Err(LoadErrorKind::UnsupportedVersion(version));
    }
    match (body.len() as u64).cmp(&body_len) {
        std::cmp::Ordering::Less => return Err(LoadErrorKind::Truncated),
        std::cmp::Ordering::Greater => {
            return Err(LoadErrorKind::Corrupted(
                "unexpected data after end of file",
            ));
        }
        std::cmp::Ordering::Equal => {}
    }
    if fnv1a(body) != body_hash {
        return Err(LoadErrorKind::Corrupted("body checksum mismatch"));
    }

    // The checksums passed, so any structural problem below means the file was
    // written incorrectly (or collided), and is reported as corruption.
    decode_body(body, now).map_err(|kind| match kind {
        LoadErrorKind::Truncated => LoadErrorKind::Corrupted("entry extends past end of body"),
        other => other,
    })
}

fn decode_body(body: &[u8], now: u64) -> Result<HashMap<String, Entry>, LoadErrorKind> {
    let mut r = Reader::new(body);
    let count = r.u64()?;
    // Each entry takes at least 17 bytes, which bounds the allocation.
    let capacity = usize::try_from(count)
        .unwrap_or(usize::MAX)
        .min(r.remaining() / 17);
    let mut entries = HashMap::with_capacity(capacity);

    for _ in 0..count {
        let key_len = r.len()?;
        let key = String::from_utf8(r.bytes(key_len)?.to_vec())
            .map_err(|_| LoadErrorKind::Corrupted("key is not valid UTF-8"))?;
        let value_len = r.len()?;
        let value = r.bytes(value_len)?.to_vec();
        let expires_at = match r.u8()? {
            TTL_NONE => None,
            TTL_SOME => Some(now.saturating_add(r.u64()?)),
            _ => return Err(LoadErrorKind::Corrupted("invalid expiry tag")),
        };
        if entries.insert(key, Entry { value, expires_at }).is_some() {
            return Err(LoadErrorKind::Corrupted("duplicate key"));
        }
    }
    if r.remaining() != 0 {
        return Err(LoadErrorKind::Corrupted("unexpected data after last entry"));
    }
    Ok(entries)
}

/// A cursor over a byte slice; running out of bytes is reported as truncation.
struct Reader<'a> {
    buf: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf }
    }

    fn remaining(&self) -> usize {
        self.buf.len()
    }

    fn bytes(&mut self, n: usize) -> Result<&'a [u8], LoadErrorKind> {
        if n > self.buf.len() {
            return Err(LoadErrorKind::Truncated);
        }
        let (head, tail) = self.buf.split_at(n);
        self.buf = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], LoadErrorKind> {
        let mut out = [0; N];
        out.copy_from_slice(self.bytes(N)?);
        Ok(out)
    }

    fn u8(&mut self) -> Result<u8, LoadErrorKind> {
        Ok(self.array::<1>()?[0])
    }

    fn u32(&mut self) -> Result<u32, LoadErrorKind> {
        self.array().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Result<u64, LoadErrorKind> {
        self.array().map(u64::from_le_bytes)
    }

    /// Reads a `u64` length; a length that cannot fit in memory is truncation.
    fn len(&mut self) -> Result<usize, LoadErrorKind> {
        usize::try_from(self.u64()?).map_err(|_| LoadErrorKind::Truncated)
    }
}

fn put_u64(out: &mut Vec<u8>, n: u64) {
    out.extend_from_slice(&n.to_le_bytes());
}

/// 64-bit FNV-1a hash.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Atomically writes bytes produced by [`Store::encode`] to `path`.
pub(crate) fn write_encoded(path: &Path, bytes: &[u8]) -> Result<(), SaveError> {
    write_atomically(path, bytes).map_err(|source| SaveError::new(path, source))
}

/// Writes `bytes` to a unique temporary file beside `path`, syncs it, and renames it over `path`.
fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let mut tmp_name = file_name.to_os_string();
    tmp_name.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = path.with_file_name(tmp_name);

    let result = (|| {
        let mut file = File::create_new(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
        return result;
    }

    // Make the rename itself durable. Not all platforms allow opening a directory.
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        let dir = if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        };
        File::open(dir)?.sync_all()?;
    }
    Ok(())
}

/// An error from [`Store::save`].
///
/// Saving can only fail because of I/O; the underlying [`io::Error`] is
/// available through [`source`](std::error::Error::source) and
/// [`io_error`](Self::io_error).
pub struct SaveError {
    path: PathBuf,
    source: io::Error,
    backtrace: Backtrace,
}

impl SaveError {
    fn new(path: &Path, source: io::Error) -> Self {
        Self {
            path: path.to_path_buf(),
            source,
            backtrace: Backtrace::capture(),
        }
    }

    /// The path that was being saved to.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The underlying I/O error.
    #[must_use]
    pub fn io_error(&self) -> &io::Error {
        &self.source
    }
}

impl fmt::Debug for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}\n\nBacktrace:\n{}", self.backtrace)
    }
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "failed to save store to {}: {}",
            self.path.display(),
            self.source
        )
    }
}

impl std::error::Error for SaveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// An error from [`Store::load`].
///
/// Use the `is_*` methods to find out what went wrong. Exactly one of them
/// returns `true`. More cases may be added in future versions.
pub struct LoadError {
    path: PathBuf,
    kind: LoadErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum LoadErrorKind {
    NotFound(io::Error),
    Io(io::Error),
    Truncated,
    Corrupted(&'static str),
    UnsupportedVersion(u32),
}

impl LoadError {
    fn new(path: &Path, kind: LoadErrorKind) -> Self {
        Self {
            path: path.to_path_buf(),
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// The path that was being loaded.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The file does not exist.
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        matches!(self.kind, LoadErrorKind::NotFound(_))
    }

    /// Reading the file failed for a reason other than it not existing,
    /// such as missing permissions. See [`io_error`](Self::io_error).
    #[must_use]
    pub fn is_io(&self) -> bool {
        matches!(self.kind, LoadErrorKind::Io(_))
    }

    /// The file ends before the data it describes, for example because a
    /// copy was cut short.
    #[must_use]
    pub fn is_truncated(&self) -> bool {
        matches!(self.kind, LoadErrorKind::Truncated)
    }

    /// The file is not a kvlite file or its contents are damaged.
    #[must_use]
    pub fn is_corrupted(&self) -> bool {
        matches!(self.kind, LoadErrorKind::Corrupted(_))
    }

    /// The file is a kvlite file written in a format version this library
    /// does not understand. See [`unsupported_version`](Self::unsupported_version).
    #[must_use]
    pub fn is_unsupported_version(&self) -> bool {
        matches!(self.kind, LoadErrorKind::UnsupportedVersion(_))
    }

    /// The underlying I/O error, if this is a not-found or other I/O error.
    #[must_use]
    pub fn io_error(&self) -> Option<&io::Error> {
        match &self.kind {
            LoadErrorKind::NotFound(e) | LoadErrorKind::Io(e) => Some(e),
            _ => None,
        }
    }

    /// The format version found in the file, if it is unsupported.
    #[must_use]
    pub fn unsupported_version(&self) -> Option<u32> {
        match self.kind {
            LoadErrorKind::UnsupportedVersion(v) => Some(v),
            _ => None,
        }
    }
}

impl fmt::Debug for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}\n\nBacktrace:\n{}", self.backtrace)
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path.display();
        match &self.kind {
            LoadErrorKind::NotFound(_) => write!(f, "store file {path} not found"),
            LoadErrorKind::Io(e) => write!(f, "failed to read store file {path}: {e}"),
            LoadErrorKind::Truncated => write!(f, "store file {path} is truncated"),
            LoadErrorKind::Corrupted(why) => write!(f, "store file {path} is corrupted: {why}"),
            LoadErrorKind::UnsupportedVersion(v) => {
                write!(
                    f,
                    "store file {path} has unsupported format version {v} (expected {VERSION})"
                )
            }
        }
    }
}

impl std::error::Error for LoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.io_error().map(|e| e as _)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::clock::ManualClock;

    /// A unique, initially empty directory that is removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "kvlite-test-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample() -> (ManualClock, Store<ManualClock>) {
        let clock = ManualClock::new();
        let mut s = Store::new(clock.clone());
        s.set("plain", b"value".to_vec());
        s.set_with_ttl("ttl", b"soon".to_vec(), Duration::from_secs(10));
        (clock, s)
    }

    fn saved_bytes() -> Vec<u8> {
        let dir = TempDir::new();
        let path = dir.file("s.kv");
        sample().1.save(&path).unwrap();
        fs::read(&path).unwrap()
    }

    fn load_bytes(bytes: &[u8]) -> Result<Store<ManualClock>, LoadError> {
        let dir = TempDir::new();
        let path = dir.file("s.kv");
        fs::write(&path, bytes).unwrap();
        Store::load(&path, ManualClock::new())
    }

    /// Rewrites the header hashes so a deliberately modified file passes the checksums.
    fn reseal(bytes: &mut [u8]) {
        let (header, body) = bytes.split_at_mut(HEADER_LEN);
        header[12..20].copy_from_slice(&(body.len() as u64).to_le_bytes());
        header[20..28].copy_from_slice(&fnv1a(body).to_le_bytes());
        let h = fnv1a(&header[..HASHED_HEADER_LEN]);
        header[28..36].copy_from_slice(&h.to_le_bytes());
    }

    #[test]
    fn round_trip_preserves_values_and_remaining_ttl() {
        let dir = TempDir::new();
        let path = dir.file("s.kv");
        let (clock, s) = sample();
        clock.advance_millis(4_000); // 6 s left on "ttl"
        s.save(&path).unwrap();

        // The new clock is at an unrelated time; TTL is measured from loading.
        let clock2 = ManualClock::new();
        clock2.advance_millis(1_000_000);
        let loaded = Store::load(&path, clock2.clone()).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded.get("plain"), Some(b"value".to_vec()));
        clock2.advance_millis(5_999);
        assert_eq!(loaded.get("ttl"), Some(b"soon".to_vec()));
        clock2.advance_millis(1);
        assert_eq!(loaded.get("ttl"), None);
        clock2.advance_millis(u64::MAX / 2);
        assert_eq!(loaded.get("plain"), Some(b"value".to_vec()));
    }

    #[test]
    fn ten_seconds_left_expires_ten_seconds_after_load() {
        let dir = TempDir::new();
        let path = dir.file("s.kv");
        let clock = ManualClock::new();
        let mut s = Store::new(clock.clone());
        s.set_with_ttl("k", b"v".to_vec(), Duration::from_secs(10));
        s.save(&path).unwrap();

        // Time passes between save and load; it must not count against the TTL.
        clock.advance_millis(60_000);
        let loaded = Store::load(&path, clock.clone()).unwrap();
        clock.advance_millis(9_999);
        assert!(loaded.get("k").is_some());
        clock.advance_millis(1);
        assert!(loaded.get("k").is_none());
    }

    #[test]
    fn expired_keys_are_not_saved() {
        let dir = TempDir::new();
        let path = dir.file("s.kv");
        let (clock, s) = sample();
        clock.advance_millis(10_000);
        s.save(&path).unwrap();
        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.entries.len(), 1);
        assert!(loaded.get("ttl").is_none());
    }

    #[test]
    fn arbitrary_keys_and_values_round_trip() {
        let dir = TempDir::new();
        let path = dir.file("s.kv");
        let mut s = Store::new(ManualClock::new());
        let all_bytes: Vec<u8> = (0..=255).collect();
        let keys = [
            "",
            "\0",
            "line\nbreak",
            "tab\t=\"quote\"",
            "日本語",
            "🦀",
            "\u{10FFFF}",
        ];
        for key in keys {
            s.set(key, all_bytes.clone());
        }
        s.set("empty", Vec::new());
        s.set("big", vec![0xAB; 1 << 20]);
        s.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.len(), keys.len() + 2);
        for key in keys {
            assert_eq!(loaded.get(key).as_ref(), Some(&all_bytes), "key {key:?}");
        }
        assert_eq!(loaded.get("empty"), Some(Vec::new()));
        assert_eq!(loaded.get("big"), Some(vec![0xAB; 1 << 20]));
    }

    #[test]
    fn empty_store_round_trips() {
        let dir = TempDir::new();
        let path = dir.file("s.kv");
        Store::new(ManualClock::new()).save(&path).unwrap();
        assert!(Store::load(&path, ManualClock::new()).unwrap().is_empty());
    }

    #[test]
    fn save_replaces_existing_file_and_leaves_no_temp_files() {
        let dir = TempDir::new();
        let path = dir.file("s.kv");
        fs::write(&path, b"old junk").unwrap();
        let mut s = Store::new(ManualClock::new());
        s.set("a", b"1".to_vec());
        s.save(&path).unwrap();
        s.set("b", b"2".to_vec());
        s.save(&path).unwrap();
        assert_eq!(Store::load(&path, ManualClock::new()).unwrap().len(), 2);
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[test]
    fn save_to_missing_directory_fails_without_touching_anything() {
        let dir = TempDir::new();
        let path = dir.file("no-such-dir").join("s.kv");
        let err = sample().1.save(&path).unwrap_err();
        assert_eq!(err.path(), path);
        assert_eq!(err.io_error().kind(), io::ErrorKind::NotFound);
        assert!(std::error::Error::source(&err).is_some());
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
    }

    #[test]
    fn load_missing_file_is_not_found() {
        let dir = TempDir::new();
        let err = Store::load(dir.file("missing.kv"), ManualClock::new()).unwrap_err();
        assert!(err.is_not_found());
        assert!(!err.is_io() && !err.is_truncated() && !err.is_corrupted());
        assert!(err.io_error().is_some());
    }

    #[test]
    fn load_directory_is_io_error() {
        let dir = TempDir::new();
        let err = Store::load(&dir.0, ManualClock::new()).unwrap_err();
        assert!(err.is_io(), "{err}");
        assert!(!err.is_not_found());
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn every_truncation_is_reported_as_truncated() {
        let bytes = saved_bytes();
        for len in 0..bytes.len() {
            let err = load_bytes(&bytes[..len]).unwrap_err();
            assert!(err.is_truncated(), "len {len}: {err}");
        }
    }

    #[test]
    fn every_single_byte_flip_is_detected() {
        let bytes = saved_bytes();
        for i in 0..bytes.len() {
            let mut bad = bytes.clone();
            bad[i] ^= 0x01;
            let err = load_bytes(&bad).unwrap_err();
            assert!(err.is_corrupted(), "byte {i}: {err}");
        }
    }

    #[test]
    fn trailing_data_is_corrupted() {
        let mut bytes = saved_bytes();
        bytes.push(0);
        assert!(load_bytes(&bytes).unwrap_err().is_corrupted());
    }

    #[test]
    fn foreign_file_is_corrupted() {
        assert!(
            load_bytes(b"hello, world, this is not a store file at all")
                .unwrap_err()
                .is_corrupted()
        );
        assert!(load_bytes(b"{}").unwrap_err().is_corrupted());
    }

    #[test]
    fn future_version_is_unsupported() {
        let mut bytes = saved_bytes();
        bytes[8..12].copy_from_slice(&2u32.to_le_bytes());
        reseal(&mut bytes);
        let err = load_bytes(&bytes).unwrap_err();
        assert!(err.is_unsupported_version(), "{err}");
        assert_eq!(err.unsupported_version(), Some(2));
    }

    #[test]
    fn structurally_invalid_body_with_valid_checksums_is_corrupted() {
        let header_only = || saved_bytes()[..HEADER_LEN].to_vec();
        let entry = |key: &[u8], tag: u8| {
            let mut b = Vec::new();
            put_u64(&mut b, key.len() as u64);
            b.extend_from_slice(key);
            put_u64(&mut b, 0);
            b.push(tag);
            b
        };
        let file = |count: u64, entries: &[Vec<u8>]| {
            let mut bytes = header_only();
            put_u64(&mut bytes, count);
            for e in entries {
                bytes.extend_from_slice(e);
            }
            reseal(&mut bytes);
            bytes
        };

        let cases = [
            ("bad utf-8", file(1, &[entry(&[0xFF], TTL_NONE)])),
            ("bad tag", file(1, &[entry(b"k", 7)])),
            (
                "duplicate",
                file(2, &[entry(b"k", TTL_NONE), entry(b"k", TTL_NONE)]),
            ),
            ("count too high", file(2, &[entry(b"k", TTL_NONE)])),
            ("count too low", file(0, &[entry(b"k", TTL_NONE)])),
            ("huge count", file(u64::MAX, &[])),
            ("huge key length", {
                let mut bytes = header_only();
                put_u64(&mut bytes, 1);
                put_u64(&mut bytes, u64::MAX);
                reseal(&mut bytes);
                bytes
            }),
        ];
        for (name, bytes) in cases {
            let err = load_bytes(&bytes).unwrap_err();
            assert!(err.is_corrupted(), "{name}: {err}");
        }
        // Sanity check: the helpers build a valid file when nothing is wrong.
        assert_eq!(
            load_bytes(&file(1, &[entry(b"k", TTL_NONE)]))
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn error_messages_name_the_path() {
        let dir = TempDir::new();
        let path = dir.file("missing.kv");
        let err = Store::load(&path, ManualClock::new()).unwrap_err();
        assert_eq!(err.path(), path);
        assert!(err.to_string().contains("missing.kv"), "{err}");
    }

    #[test]
    fn errors_are_send_sync_static() {
        fn check<T: std::error::Error + Send + Sync + 'static>() {}
        check::<SaveError>();
        check::<LoadError>();
    }
}
