//! Saving a [`Store`] to a file and loading it back.
//!
//! # File format
//!
//! All integers are little-endian.
//!
//! ```text
//! header (28 bytes)
//!   magic        8 bytes   b"KVLITEDB"
//!   version      u32       currently 1
//!   payload_len  u64       length of the payload in bytes
//!   payload_crc  u32       CRC-32 (IEEE) of the payload
//!   header_crc   u32       CRC-32 (IEEE) of the preceding 24 header bytes
//! payload
//!   entry_count  u64
//!   entry_count times:
//!     key_len    u64
//!     key        key_len bytes, UTF-8
//!     value_len  u64
//!     value      value_len bytes
//!     ttl_tag    u8        0 = never expires, 1 = expires
//!     ttl_ms     u64       only if ttl_tag == 1: milliseconds left at save time
//! ```
//!
//! Lengths are explicit, so keys and values may contain any bytes. The
//! header's own checksum and the recorded payload length let a reader tell a
//! truncated file (fewer bytes than the header promises) apart from a
//! corrupted one (checksum mismatch, bad structure, or extra bytes). The magic
//! and version are always the first 12 bytes, so a file written by a future
//! format version is reported as unsupported rather than corrupted.

use std::backtrace::Backtrace;
use std::collections::HashSet;
use std::error::Error as StdError;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{Entry, Store};
use crate::clock::Clock;

const MAGIC: [u8; 8] = *b"KVLITEDB";
const VERSION: u32 = 1;
/// Bytes covered by `header_crc`: magic, version, payload length, payload CRC.
const HEADER_PREFIX_LEN: usize = 8 + 4 + 8 + 4;
const HEADER_LEN: usize = HEADER_PREFIX_LEN + 4;
/// Smallest possible encoded entry: two empty lengths and a "never expires" tag.
const MIN_ENTRY_LEN: usize = 8 + 8 + 1;

const TTL_NEVER: u8 = 0;
const TTL_EXPIRES: u8 = 1;

impl<C: Clock> Store<C> {
    /// Writes every live key, its value, and its remaining time-to-live to `path`.
    ///
    /// Expired entries are not written. A key with a TTL is saved with the time
    /// it had left when `save` was called; see [`Store::load`].
    ///
    /// The file is written to a temporary file in the same directory and then
    /// renamed over `path`, so an existing file at `path` is either fully
    /// replaced or left untouched, never partially overwritten.
    ///
    /// # Errors
    ///
    /// Returns a [`SaveError`] if the file cannot be created, written, synced,
    /// or renamed into place, or if `path` does not name a file.
    ///
    /// # Examples
    ///
    /// ```
    /// use kvlite::Store;
    /// use kvlite::clock::SystemClock;
    ///
    /// # let dir = std::env::temp_dir().join(format!("kvlite-doc-save-{}", std::process::id()));
    /// # std::fs::create_dir_all(&dir).unwrap();
    /// let path = dir.join("store.kvlite");
    /// let mut store = Store::new(SystemClock);
    /// store.set("k", b"v".to_vec());
    /// store.save(&path)?;
    ///
    /// let loaded = Store::load(&path, SystemClock)?;
    /// assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
    /// # std::fs::remove_dir_all(&dir).unwrap();
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), SaveError> {
        let path = path.as_ref();
        let bytes = self.encode();
        write_atomically(path, &bytes).map_err(|source| SaveError::new(path, source))
    }

    /// Reads a file written by [`Store::save`] into a new store that uses `clock`.
    ///
    /// A key saved with `d` time left expires `d` after it is loaded,
    /// as measured by `clock`. Keys saved without a TTL never expire.
    ///
    /// # Errors
    ///
    /// Returns a [`LoadError`]. Exactly one of its `is_*` methods returns
    /// `true`, distinguishing a missing file, another I/O error, a truncated
    /// file, a corrupted file, and a file from an unsupported format version.
    ///
    /// # Examples
    ///
    /// ```
    /// use kvlite::Store;
    /// use kvlite::clock::SystemClock;
    ///
    /// let err = Store::load("/definitely/not/here.kvlite", SystemClock).unwrap_err();
    /// assert!(err.is_not_found());
    /// ```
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
        let decoded = decode(&bytes).map_err(|kind| LoadError::new(path, kind))?;

        let now = clock.now_millis();
        let entries = decoded
            .into_iter()
            .map(|(key, value, ttl_ms)| {
                let expires_at = ttl_ms.map(|ms| now.saturating_add(ms));
                (key, Entry { value, expires_at })
            })
            .collect();
        Ok(Self { clock, entries })
    }

    /// Serializes all live entries, with TTLs relative to the current time.
    fn encode(&self) -> Vec<u8> {
        let now = self.clock.now_millis();
        let mut payload = Vec::new();
        let live: Vec<_> = self.entries.iter().filter(|(_, e)| e.is_live(now)).collect();

        put_len(&mut payload, live.len());
        for (key, entry) in live {
            put_len(&mut payload, key.len());
            payload.extend_from_slice(key.as_bytes());
            put_len(&mut payload, entry.value.len());
            payload.extend_from_slice(&entry.value);
            match entry.expires_at {
                None => payload.push(TTL_NEVER),
                Some(at) => {
                    payload.push(TTL_EXPIRES);
                    payload.extend_from_slice(&at.saturating_sub(now).to_le_bytes());
                }
            }
        }

        let mut out = Vec::with_capacity(HEADER_LEN + payload.len());
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        put_len(&mut out, payload.len());
        out.extend_from_slice(&crc32(&payload).to_le_bytes());
        let header_crc = crc32(&out);
        out.extend_from_slice(&header_crc.to_le_bytes());
        out.extend_from_slice(&payload);
        out
    }
}

/// A decoded entry: key, value, and milliseconds left (`None` = never expires).
type DecodedEntry = (String, Vec<u8>, Option<u64>);

/// Parses a whole file, classifying every failure.
fn decode(bytes: &[u8]) -> Result<Vec<DecodedEntry>, LoadErrorKind> {
    // Magic: a short file that matches as far as it goes was cut off;
    // anything else is not one of our files.
    let magic_seen = &bytes[..bytes.len().min(MAGIC.len())];
    if magic_seen != &MAGIC[..magic_seen.len()] {
        return Err(LoadErrorKind::Corrupted("not a kvlite file (bad magic)"));
    }
    if bytes.len() < MAGIC.len() + 4 {
        return Err(LoadErrorKind::Truncated);
    }
    let version = read_u32(&bytes[MAGIC.len()..]);
    if version != VERSION {
        return Err(LoadErrorKind::UnsupportedVersion(version));
    }
    if bytes.len() < HEADER_LEN {
        return Err(LoadErrorKind::Truncated);
    }
    let (header, payload) = bytes.split_at(HEADER_LEN);
    if crc32(&header[..HEADER_PREFIX_LEN]) != read_u32(&header[HEADER_PREFIX_LEN..]) {
        return Err(LoadErrorKind::Corrupted("header checksum mismatch"));
    }
    let payload_len = read_u64(&header[12..]);
    let payload_crc = read_u32(&header[20..]);
    match u64::try_from(payload.len()) {
        Ok(actual) if actual < payload_len => return Err(LoadErrorKind::Truncated),
        Ok(actual) if actual > payload_len => {
            return Err(LoadErrorKind::Corrupted("unexpected bytes after payload"));
        }
        _ => {}
    }
    if crc32(payload) != payload_crc {
        return Err(LoadErrorKind::Corrupted("payload checksum mismatch"));
    }
    // The checksum matched, so any structural problem below means the file
    // was written incorrectly or deliberately crafted: report it as corrupted.
    decode_payload(payload).map_err(LoadErrorKind::Corrupted)
}

fn decode_payload(payload: &[u8]) -> Result<Vec<DecodedEntry>, &'static str> {
    const SHORT: &str = "payload ends inside an entry";
    let mut reader = Reader(payload);
    let count = reader.len().ok_or(SHORT)?;
    // Don't trust `count` for allocation beyond what the payload could hold.
    let mut entries = Vec::with_capacity(count.min(reader.0.len() / MIN_ENTRY_LEN));
    let mut seen = HashSet::with_capacity(entries.capacity());

    for _ in 0..count {
        let key_len = reader.len().ok_or(SHORT)?;
        let key = reader.take(key_len).ok_or(SHORT)?;
        let key = String::from_utf8(key.to_vec()).map_err(|_| "key is not valid UTF-8")?;
        let value_len = reader.len().ok_or(SHORT)?;
        let value = reader.take(value_len).ok_or(SHORT)?.to_vec();
        let ttl_ms = match reader.u8().ok_or(SHORT)? {
            TTL_NEVER => None,
            TTL_EXPIRES => Some(reader.u64().ok_or(SHORT)?),
            _ => return Err("invalid TTL tag"),
        };
        if !seen.insert(key.clone()) {
            return Err("duplicate key");
        }
        entries.push((key, value, ttl_ms));
    }
    if !reader.0.is_empty() {
        return Err("unexpected bytes after last entry");
    }
    Ok(entries)
}

/// A cursor over a byte slice; every read returns `None` if too few bytes remain.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.0.len() {
            return None;
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn u64(&mut self) -> Option<u64> {
        self.take(8).map(read_u64)
    }

    /// Reads a `u64` length. Lengths that don't fit in `usize` can't fit in
    /// the remaining bytes either, so they are reported as running short.
    fn len(&mut self) -> Option<usize> {
        self.u64().and_then(|n| usize::try_from(n).ok())
    }
}

fn read_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().expect("caller checked length"))
}

fn read_u64(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes[..8].try_into().expect("caller checked length"))
}

fn put_len(out: &mut Vec<u8>, len: usize) {
    // `usize` is at most 64 bits on every platform Rust supports.
    let len = u64::try_from(len).expect("usize fits in u64");
    out.extend_from_slice(&len.to_le_bytes());
}

/// Writes `bytes` to a fresh temporary file next to `path`, then renames it over `path`.
fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path does not name a file"))?;
    let mut tmp_name = file_name.to_os_string();
    tmp_name.push(format!(".{}.{}.tmp", process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    let tmp_path = path.with_file_name(tmp_name);

    let result = (|| {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp_path, path)
    })();
    if result.is_err() {
        // Best effort: the original error is the one worth reporting.
        let _ = fs::remove_file(&tmp_path);
        return result;
    }
    sync_parent_dir(path);
    Ok(())
}

/// Best-effort flush of the directory entry created by the rename.
///
/// The new file is already in place by now, so a failure here is not reported
/// as a failed save.
fn sync_parent_dir(path: &Path) {
    #[cfg(unix)]
    {
        let dir = match path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        if let Ok(dir) = File::open(dir) {
            let _ = dir.sync_all();
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// CRC-32 (IEEE 802.3, as used by zlib and PNG).
fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            #[expect(clippy::cast_possible_truncation, reason = "i < 256")]
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                k += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    let mut crc = !0u32;
    for &b in bytes {
        crc = TABLE[((crc ^ u32::from(b)) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// An error returned by [`Store::save`].
///
/// Saving only fails because of I/O; the underlying [`io::Error`] is
/// available from [`SaveError::io_error`] and [`Error::source`](StdError::source).
pub struct SaveError {
    path: PathBuf,
    source: io::Error,
    backtrace: Backtrace,
}

impl SaveError {
    fn new(path: &Path, source: io::Error) -> Self {
        Self { path: path.to_path_buf(), source, backtrace: Backtrace::capture() }
    }

    /// The path that was being written.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The I/O error that caused the save to fail.
    #[must_use]
    pub fn io_error(&self) -> &io::Error {
        &self.source
    }

    /// Where the error was created. Empty unless backtraces are enabled,
    /// e.g. with `RUST_BACKTRACE=1`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "failed to save store to {}: {}", self.path.display(), self.source)
    }
}

impl fmt::Debug for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SaveError")
            .field("path", &self.path)
            .field("source", &self.source)
            .field("backtrace", &self.backtrace)
            .finish()
    }
}

impl StdError for SaveError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.source)
    }
}

/// An error returned by [`Store::load`].
///
/// Exactly one of the `is_*` methods returns `true` for any given error.
///
/// # Examples
///
/// ```
/// use kvlite::{LoadError, Store};
/// use kvlite::clock::SystemClock;
///
/// fn load_or_empty(path: &str) -> Result<Store, LoadError> {
///     match Store::load(path, SystemClock) {
///         Err(e) if e.is_not_found() => Ok(Store::new(SystemClock)),
///         other => other,
///     }
/// }
/// # assert!(load_or_empty("/definitely/not/here.kvlite").unwrap().is_empty());
/// ```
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
        Self { path: path.to_path_buf(), kind, backtrace: Backtrace::capture() }
    }

    /// The file does not exist.
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        matches!(self.kind, LoadErrorKind::NotFound(_))
    }

    /// Reading the file failed for a reason other than it not existing,
    /// such as missing permissions. See [`LoadError::io_error`].
    #[must_use]
    pub fn is_io(&self) -> bool {
        matches!(self.kind, LoadErrorKind::Io(_))
    }

    /// The file ends before all the data its header promises, for example
    /// because it was cut short while being copied.
    #[must_use]
    pub fn is_truncated(&self) -> bool {
        matches!(self.kind, LoadErrorKind::Truncated)
    }

    /// The file is not a valid kvlite file: wrong magic number, a checksum
    /// mismatch, malformed contents, or unexpected trailing bytes.
    #[must_use]
    pub fn is_corrupted(&self) -> bool {
        matches!(self.kind, LoadErrorKind::Corrupted(_))
    }

    /// The file is a kvlite file in a format version this library can't read.
    #[must_use]
    pub fn is_unsupported_version(&self) -> bool {
        matches!(self.kind, LoadErrorKind::UnsupportedVersion(_))
    }

    /// The underlying I/O error, if [`is_not_found`](Self::is_not_found) or
    /// [`is_io`](Self::is_io) is `true`.
    #[must_use]
    pub fn io_error(&self) -> Option<&io::Error> {
        match &self.kind {
            LoadErrorKind::NotFound(e) | LoadErrorKind::Io(e) => Some(e),
            _ => None,
        }
    }

    /// The path that was being read.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Where the error was created. Empty unless backtraces are enabled,
    /// e.g. with `RUST_BACKTRACE=1`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "failed to load store from {}: ", self.path.display())?;
        match &self.kind {
            LoadErrorKind::NotFound(_) => f.write_str("file not found"),
            LoadErrorKind::Io(e) => write!(f, "{e}"),
            LoadErrorKind::Truncated => f.write_str("file is truncated"),
            LoadErrorKind::Corrupted(why) => write!(f, "file is corrupted: {why}"),
            LoadErrorKind::UnsupportedVersion(v) => {
                write!(f, "unsupported format version {v} (expected {VERSION})")
            }
        }
    }
}

impl fmt::Debug for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoadError")
            .field("path", &self.path)
            .field("kind", &self.kind)
            .field("backtrace", &self.backtrace)
            .finish()
    }
}

impl StdError for LoadError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        self.io_error().map(|e| e as _)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::clock::ManualClock;

    /// A uniquely named directory under the system temp dir, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("kvlite-test-{}-{n}", process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn file(&self) -> PathBuf {
            self.0.join("store.kvlite")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample_bytes() -> Vec<u8> {
        let mut store = Store::new(ManualClock::new());
        store.set("forever", b"1".to_vec());
        store.set_with_ttl("ttl", b"22".to_vec(), Duration::from_secs(10));
        store.set("", Vec::new());
        store.encode()
    }

    fn load_bytes(bytes: &[u8]) -> Result<Store<ManualClock>, LoadError> {
        let dir = TempDir::new();
        fs::write(dir.file(), bytes).unwrap();
        Store::load(dir.file(), ManualClock::new())
    }

    /// Builds a file with a valid header around an arbitrary payload.
    fn with_header(version: u32, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&version.to_le_bytes());
        put_len(&mut out, payload.len());
        out.extend_from_slice(&crc32(payload).to_le_bytes());
        let header_crc = crc32(&out);
        out.extend_from_slice(&header_crc.to_le_bytes());
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn crc32_matches_reference_value() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn round_trips_arbitrary_keys_and_values() {
        let dir = TempDir::new();
        let all_bytes: Vec<u8> = (0..=255).collect();
        let keys = ["", "plain", "with\nnewline\0and nul", "ünïcödé 🔑", "\u{FEFF}bom"];

        let mut store = Store::new(ManualClock::new());
        for key in keys {
            store.set(key, all_bytes.clone());
        }
        store.set("empty value", Vec::new());
        store.set("big", vec![0xAB; 1 << 20]);
        store.save(dir.file()).unwrap();

        let loaded = Store::load(dir.file(), ManualClock::new()).unwrap();
        assert_eq!(loaded.len(), keys.len() + 2);
        for key in keys {
            assert_eq!(loaded.get(key), Some(all_bytes.clone()), "key {key:?}");
        }
        assert_eq!(loaded.get("empty value"), Some(Vec::new()));
        assert_eq!(loaded.get("big"), Some(vec![0xAB; 1 << 20]));
    }

    #[test]
    fn round_trips_empty_store() {
        let dir = TempDir::new();
        Store::new(ManualClock::new()).save(dir.file()).unwrap();
        assert!(Store::load(dir.file(), ManualClock::new()).unwrap().is_empty());
    }

    #[test]
    fn remaining_ttl_restarts_from_load_time() {
        let dir = TempDir::new();
        let save_clock = ManualClock::new();
        let mut store = Store::new(save_clock.clone());
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_secs(15));
        save_clock.advance_millis(5_000); // 10 s left.
        store.save(dir.file()).unwrap();

        // The loading clock reads a completely different time.
        let load_clock = ManualClock::new();
        load_clock.advance_millis(1_000_000);
        let loaded = Store::load(dir.file(), load_clock.clone()).unwrap();

        load_clock.advance_millis(9_999);
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
        load_clock.advance_millis(1);
        assert_eq!(loaded.get("k"), None);
    }

    #[test]
    fn keys_without_ttl_stay_without_ttl() {
        let dir = TempDir::new();
        let mut store = Store::new(ManualClock::new());
        store.set("k", b"v".to_vec());
        store.save(dir.file()).unwrap();

        let clock = ManualClock::new();
        let loaded = Store::load(dir.file(), clock.clone()).unwrap();
        clock.advance_millis(u64::MAX / 2);
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn expired_keys_are_not_saved() {
        let clock = ManualClock::new();
        let mut store = Store::new(clock.clone());
        store.set("live", b"1".to_vec());
        store.set_with_ttl("dead", b"2".to_vec(), Duration::from_millis(5));
        clock.advance_millis(5);

        let decoded = decode(&store.encode()).unwrap();
        assert_eq!(decoded, vec![("live".to_owned(), b"1".to_vec(), None)]);
    }

    #[test]
    fn save_replaces_existing_file_and_leaves_no_temp_files() {
        let dir = TempDir::new();
        let mut store = Store::new(ManualClock::new());
        store.set("k", b"old".to_vec());
        store.save(dir.file()).unwrap();
        store.set("k", b"new".to_vec());
        store.save(dir.file()).unwrap();

        let loaded = Store::load(dir.file(), ManualClock::new()).unwrap();
        assert_eq!(loaded.get("k"), Some(b"new".to_vec()));
        let names: Vec<_> = fs::read_dir(&dir.0).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, vec!["store.kvlite"]);
    }

    #[test]
    fn save_to_missing_directory_fails_and_leaves_nothing() {
        let dir = TempDir::new();
        let path = dir.0.join("missing").join("store.kvlite");
        let err = Store::new(ManualClock::new()).save(&path).unwrap_err();
        assert_eq!(err.io_error().kind(), io::ErrorKind::NotFound);
        assert_eq!(err.path(), path);
        assert!(err.source().is_some());
        assert!(err.to_string().contains("failed to save store"));
    }

    #[test]
    fn save_to_path_without_file_name_fails() {
        let err = Store::new(ManualClock::new()).save("/").unwrap_err();
        assert_eq!(err.io_error().kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn load_missing_file_is_not_found() {
        let dir = TempDir::new();
        let err = Store::load(dir.file(), ManualClock::new()).unwrap_err();
        assert!(err.is_not_found());
        assert!(!err.is_io() && !err.is_truncated() && !err.is_corrupted());
        assert_eq!(err.io_error().unwrap().kind(), io::ErrorKind::NotFound);
        assert!(err.source().is_some());
        assert_eq!(err.path(), dir.file());
    }

    #[test]
    fn load_directory_is_io_error() {
        let dir = TempDir::new();
        let err = Store::load(&dir.0, ManualClock::new()).unwrap_err();
        assert!(err.is_io(), "{err}");
        assert!(!err.is_not_found());
        assert!(err.io_error().is_some());
    }

    #[test]
    fn every_truncation_is_reported_as_truncated() {
        let bytes = sample_bytes();
        for len in 0..bytes.len() {
            let err = load_bytes(&bytes[..len]).unwrap_err();
            assert!(err.is_truncated(), "len {len}: {err}");
            assert!(err.io_error().is_none() && err.source().is_none());
        }
        assert!(load_bytes(&bytes).is_ok());
    }

    #[test]
    fn every_single_byte_flip_is_detected() {
        let bytes = sample_bytes();
        for i in 0..bytes.len() {
            let mut bad = bytes.clone();
            bad[i] ^= 0x01;
            let err = load_bytes(&bad).unwrap_err();
            // A flipped version field is indistinguishable from a newer file.
            let in_version = (8..12).contains(&i);
            assert!(
                err.is_corrupted() || (in_version && err.is_unsupported_version()),
                "byte {i}: {err}"
            );
        }
    }

    #[test]
    fn trailing_bytes_are_corrupted() {
        let mut bytes = sample_bytes();
        bytes.push(0);
        assert!(load_bytes(&bytes).unwrap_err().is_corrupted());
    }

    #[test]
    fn foreign_file_is_corrupted() {
        assert!(load_bytes(b"hello, world! this is not a kvlite file").unwrap_err().is_corrupted());
        assert!(load_bytes(b"K").unwrap_err().is_truncated());
        assert!(load_bytes(b"X").unwrap_err().is_corrupted());
    }

    #[test]
    fn newer_version_is_unsupported() {
        let err = load_bytes(&with_header(2, &[])).unwrap_err();
        assert!(err.is_unsupported_version(), "{err}");
        assert!(err.to_string().contains("version 2"));
    }

    #[test]
    fn structurally_invalid_payloads_with_valid_checksums_are_corrupted() {
        let entry = |key: &[u8], tag: u8| {
            let mut p = Vec::new();
            put_len(&mut p, key.len());
            p.extend_from_slice(key);
            put_len(&mut p, 0);
            p.push(tag);
            p
        };
        let with_count = |count: usize, body: &[u8]| {
            let mut p = Vec::new();
            put_len(&mut p, count);
            p.extend_from_slice(body);
            p
        };
        let k = entry(b"k", TTL_NEVER);
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("empty payload", Vec::new()),
            ("count too high", with_count(2, &k)),
            ("huge count", with_count(usize::MAX, &k)),
            ("bad utf-8", with_count(1, &entry(&[0xFF, 0xFE], TTL_NEVER))),
            ("bad tag", with_count(1, &entry(b"k", 7))),
            ("missing ttl", with_count(1, &entry(b"k", TTL_EXPIRES))),
            ("duplicate", with_count(2, &[k.clone(), k.clone()].concat())),
            ("extra after entries", with_count(1, &[k.clone(), vec![0]].concat())),
            ("huge key length", with_count(1, &u64::MAX.to_le_bytes())),
        ];
        for (name, payload) in cases {
            let err = load_bytes(&with_header(VERSION, &payload)).unwrap_err();
            assert!(err.is_corrupted(), "{name}: {err}");
        }
        assert!(load_bytes(&with_header(VERSION, &with_count(1, &k))).is_ok());
    }

    #[test]
    fn display_messages_name_the_failure() {
        let bytes = sample_bytes();
        let truncated = load_bytes(&bytes[..bytes.len() - 1]).unwrap_err();
        assert!(truncated.to_string().contains("truncated"), "{truncated}");
        let corrupted = load_bytes(b"nope nope nope nope nope nope").unwrap_err();
        assert!(corrupted.to_string().contains("corrupted"), "{corrupted}");
    }

    #[test]
    fn errors_are_send_sync_and_static() {
        fn check<T: StdError + Send + Sync + 'static>() {}
        check::<SaveError>();
        check::<LoadError>();
    }
}
