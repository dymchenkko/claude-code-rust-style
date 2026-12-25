//! Saving a [`Store`] to a file and loading it back.
//!
//! # File format
//!
//! A snapshot file is a fixed-size header followed by a body. All integers
//! are unsigned and little-endian.
//!
//! Header (36 bytes):
//!
//! | Offset | Size | Field                                   |
//! |--------|------|-----------------------------------------|
//! | 0      | 8    | Magic bytes `b"KVLITE\0\0"`             |
//! | 8      | 4    | Format version, currently 1             |
//! | 12     | 8    | Number of entries in the body           |
//! | 20     | 8    | Length of the body in bytes             |
//! | 28     | 4    | CRC-32 of the body                      |
//! | 32     | 4    | CRC-32 of header bytes 0..32            |
//!
//! The body is the entries back to back, each laid out as:
//!
//! | Size | Field                                                   |
//! |------|---------------------------------------------------------|
//! | 8    | Key length `K`                                          |
//! | `K`  | Key, UTF-8                                              |
//! | 8    | Value length `V`                                        |
//! | `V`  | Value                                                   |
//! | 1    | Expiry tag: 0 = never expires, 1 = has a time-to-live   |
//! | 8    | Remaining time-to-live in milliseconds (only if tag 1)  |
//!
//! Because the header records the body length and both parts are
//! checksummed, a file that ends early is reported as
//! [`LoadError::Truncated`], while damaged contents are reported as
//! [`LoadError::Corrupt`].

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::{error, fmt, process};

use super::{Entry, Store};
use crate::clock::Clock;

const MAGIC: [u8; 8] = *b"KVLITE\0\0";
const VERSION: u32 = 1;
const HEADER_LEN: usize = 36;
/// Length of the header prefix covered by the header checksum.
const HEADER_CHECKED_LEN: usize = 32;
const TAG_NO_EXPIRY: u8 = 0;
const TAG_EXPIRY: u8 = 1;
/// Smallest possible encoded entry: two length prefixes and a tag.
const MIN_ENTRY_LEN: usize = 8 + 8 + 1;

/// An error returned by [`Store::load`].
#[derive(Debug)]
#[non_exhaustive]
pub enum LoadError {
    /// The file does not exist.
    NotFound,
    /// The file could not be read.
    Io(io::Error),
    /// The file ends before all of the data its header describes, for
    /// example because a write was interrupted.
    Truncated,
    /// The file is not a valid snapshot.
    Corrupt(Corruption),
}

/// The way in which a snapshot file is corrupt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Corruption {
    /// The file does not start with the snapshot magic bytes.
    BadMagic,
    /// The file was written in a format version this library cannot read.
    UnsupportedVersion(u32),
    /// The header does not match its checksum.
    HeaderChecksumMismatch,
    /// The body does not match its checksum.
    BodyChecksumMismatch,
    /// The file is longer than its header says.
    TrailingData,
    /// The body's checksum matches, but its entries cannot be decoded or do
    /// not match the entry count in the header.
    MalformedBody,
    /// A key is not valid UTF-8.
    InvalidKey,
    /// The same key appears more than once.
    DuplicateKey,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("snapshot file not found"),
            Self::Io(err) => write!(f, "failed to read snapshot file: {err}"),
            Self::Truncated => f.write_str("snapshot file is truncated"),
            Self::Corrupt(corruption) => write!(f, "snapshot file is corrupt: {corruption}"),
        }
    }
}

impl error::Error for LoadError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl fmt::Display for Corruption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadMagic => f.write_str("not a kvlite snapshot"),
            Self::UnsupportedVersion(version) => {
                write!(f, "unsupported format version {version}")
            }
            Self::HeaderChecksumMismatch => f.write_str("header checksum mismatch"),
            Self::BodyChecksumMismatch => f.write_str("body checksum mismatch"),
            Self::TrailingData => f.write_str("unexpected data after the body"),
            Self::MalformedBody => f.write_str("malformed body"),
            Self::InvalidKey => f.write_str("key is not valid UTF-8"),
            Self::DuplicateKey => f.write_str("duplicate key"),
        }
    }
}

impl From<Corruption> for LoadError {
    fn from(corruption: Corruption) -> Self {
        Self::Corrupt(corruption)
    }
}

impl<C: Clock> Store<C> {
    /// Writes all live values and their remaining time-to-live to `path`.
    ///
    /// The snapshot is written to a temporary file in the same directory and
    /// then renamed over `path`, so a failed or interrupted save leaves any
    /// previous file at `path` intact.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be written, for example because
    /// the directory does not exist or is not writable.
    pub fn save(&self, path: impl AsRef<Path>) -> io::Result<()> {
        let path = path.as_ref();
        let temp_path = temp_path_for(path)?;
        let result = self
            .write_snapshot(&temp_path)
            .and_then(|()| fs::rename(&temp_path, path));
        if result.is_err() {
            // Best-effort cleanup; the original error is more useful.
            let _ = fs::remove_file(&temp_path);
        }
        result?;
        sync_parent_dir(path)
    }

    /// Reads a snapshot written by [`Store::save`] into a new store that uses
    /// `clock`.
    ///
    /// Remaining time-to-live is measured from the moment of loading: a value
    /// saved with 10 seconds left expires 10 seconds after this call,
    /// according to `clock`.
    ///
    /// # Errors
    ///
    /// Returns [`LoadError::NotFound`] if `path` does not exist,
    /// [`LoadError::Io`] if it cannot be read, [`LoadError::Truncated`] if it
    /// ends early, and [`LoadError::Corrupt`] if its contents are invalid.
    pub fn load(path: impl AsRef<Path>, clock: C) -> Result<Self, LoadError> {
        let data = fs::read(path).map_err(|err| match err.kind() {
            io::ErrorKind::NotFound => LoadError::NotFound,
            _ => LoadError::Io(err),
        })?;
        let entries = decode(&data, clock.now_millis())?;
        Ok(Self { clock, entries })
    }

    /// Writes a complete snapshot to a new file at `path` and syncs it.
    fn write_snapshot(&self, path: &Path) -> io::Result<()> {
        let now = self.clock.now_millis();
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)?;
        // Reserve space for the header, which is filled in once the body's
        // length and checksum are known.
        file.write_all(&[0; HEADER_LEN])?;

        let mut body = BodyWriter::new(BufWriter::new(&file));
        let mut entry_count: u64 = 0;
        for (key, entry) in &self.entries {
            if !entry.is_live(now) {
                continue;
            }
            body.write_len_prefixed(key.as_bytes())?;
            body.write_len_prefixed(&entry.value)?;
            match entry.expires_at {
                None => body.write_all(&[TAG_NO_EXPIRY])?,
                Some(expires_at) => {
                    body.write_all(&[TAG_EXPIRY])?;
                    // Live entries satisfy `now < expires_at`.
                    body.write_all(&(expires_at - now).to_le_bytes())?;
                }
            }
            entry_count += 1;
        }
        let (body_len, body_crc) = body.finish()?;

        file.seek(SeekFrom::Start(0))?;
        file.write_all(&encode_header(entry_count, body_len, body_crc))?;
        file.sync_all()
    }
}

/// Parsed contents of a snapshot header.
struct Header {
    entry_count: u64,
    body_len: u64,
    body_crc: u32,
}

fn encode_header(entry_count: u64, body_len: u64, body_crc: u32) -> [u8; HEADER_LEN] {
    let mut header = [0; HEADER_LEN];
    header[0..8].copy_from_slice(&MAGIC);
    header[8..12].copy_from_slice(&VERSION.to_le_bytes());
    header[12..20].copy_from_slice(&entry_count.to_le_bytes());
    header[20..28].copy_from_slice(&body_len.to_le_bytes());
    header[28..32].copy_from_slice(&body_crc.to_le_bytes());
    let header_crc = crc32(&header[..HEADER_CHECKED_LEN]);
    header[32..36].copy_from_slice(&header_crc.to_le_bytes());
    header
}

fn decode_header(data: &[u8]) -> Result<Header, LoadError> {
    // Check whatever part of the magic is present first, so that a short file
    // that is not a snapshot at all is reported as such rather than as
    // truncated.
    let magic_len = data.len().min(MAGIC.len());
    if data[..magic_len] != MAGIC[..magic_len] {
        return Err(Corruption::BadMagic.into());
    }
    if data.len() < HEADER_LEN {
        return Err(LoadError::Truncated);
    }
    let version = u32::from_le_bytes(data[8..12].try_into().unwrap());
    if version != VERSION {
        return Err(Corruption::UnsupportedVersion(version).into());
    }
    let header_crc = u32::from_le_bytes(data[32..36].try_into().unwrap());
    if crc32(&data[..HEADER_CHECKED_LEN]) != header_crc {
        return Err(Corruption::HeaderChecksumMismatch.into());
    }
    Ok(Header {
        entry_count: u64::from_le_bytes(data[12..20].try_into().unwrap()),
        body_len: u64::from_le_bytes(data[20..28].try_into().unwrap()),
        body_crc: u32::from_le_bytes(data[28..32].try_into().unwrap()),
    })
}

/// Decodes a snapshot, treating remaining time-to-live as relative to `now`.
fn decode(data: &[u8], now: u64) -> Result<HashMap<String, Entry>, LoadError> {
    let header = decode_header(data)?;
    let body = &data[HEADER_LEN..];
    // A body too large to address cannot be in memory, so the file is short.
    let body_len = usize::try_from(header.body_len).map_err(|_| LoadError::Truncated)?;
    if body.len() < body_len {
        return Err(LoadError::Truncated);
    }
    if body.len() > body_len {
        return Err(Corruption::TrailingData.into());
    }
    if crc32(body) != header.body_crc {
        return Err(Corruption::BodyChecksumMismatch.into());
    }

    // Don't trust the entry count for preallocation beyond what the body
    // could possibly hold.
    let capacity = usize::try_from(header.entry_count)
        .unwrap_or(usize::MAX)
        .min(body.len() / MIN_ENTRY_LEN);
    let mut entries = HashMap::with_capacity(capacity);
    let mut reader = BodyReader { remaining: body };
    for _ in 0..header.entry_count {
        let key = reader.read_len_prefixed()?;
        let key = String::from_utf8(key.to_vec()).map_err(|_| Corruption::InvalidKey)?;
        let value = reader.read_len_prefixed()?.to_vec();
        let expires_at = match reader.read_u8()? {
            TAG_NO_EXPIRY => None,
            TAG_EXPIRY => Some(now.saturating_add(reader.read_u64()?)),
            _ => return Err(Corruption::MalformedBody.into()),
        };
        if entries.insert(key, Entry { value, expires_at }).is_some() {
            return Err(Corruption::DuplicateKey.into());
        }
    }
    if !reader.remaining.is_empty() {
        return Err(Corruption::MalformedBody.into());
    }
    Ok(entries)
}

/// Writes body bytes while tracking their total length and checksum.
struct BodyWriter<W> {
    inner: W,
    len: u64,
    crc: Crc32,
}

impl<W: Write> BodyWriter<W> {
    fn new(inner: W) -> Self {
        Self {
            inner,
            len: 0,
            crc: Crc32::new(),
        }
    }

    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.inner.write_all(bytes)?;
        self.len += usize_to_u64(bytes.len());
        self.crc.update(bytes);
        Ok(())
    }

    fn write_len_prefixed(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.write_all(&usize_to_u64(bytes.len()).to_le_bytes())?;
        self.write_all(bytes)
    }

    /// Flushes the writer and returns the body's length and checksum.
    fn finish(mut self) -> io::Result<(u64, u32)> {
        self.inner.flush()?;
        Ok((self.len, self.crc.finish()))
    }
}

/// Reads body fields, reporting any overrun as a malformed body.
///
/// The body's length and checksum have already been verified when this is
/// used, so running out of bytes means the content itself is invalid rather
/// than that the file was cut short.
struct BodyReader<'a> {
    remaining: &'a [u8],
}

impl<'a> BodyReader<'a> {
    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], Corruption> {
        if self.remaining.len() < len {
            return Err(Corruption::MalformedBody);
        }
        let (bytes, rest) = self.remaining.split_at(len);
        self.remaining = rest;
        Ok(bytes)
    }

    fn read_u8(&mut self) -> Result<u8, Corruption> {
        Ok(self.read_bytes(1)?[0])
    }

    fn read_u64(&mut self) -> Result<u64, Corruption> {
        Ok(u64::from_le_bytes(self.read_bytes(8)?.try_into().unwrap()))
    }

    fn read_len_prefixed(&mut self) -> Result<&'a [u8], Corruption> {
        let len = usize::try_from(self.read_u64()?).map_err(|_| Corruption::MalformedBody)?;
        self.read_bytes(len)
    }
}

fn usize_to_u64(n: usize) -> u64 {
    u64::try_from(n).expect("usize values fit in u64 on supported platforms")
}

/// Returns a unique temporary path in the same directory as `path`.
fn temp_path_for(path: &Path) -> io::Result<PathBuf> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let file_name = path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "snapshot path has no file name",
        )
    })?;
    let mut temp_name = OsString::from(file_name);
    temp_name.push(format!(
        ".tmp.{}.{}",
        process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    Ok(path.with_file_name(temp_name))
}

/// Makes a rename into `path`'s directory durable.
#[cfg(unix)]
fn sync_parent_dir(path: &Path) -> io::Result<()> {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    File::open(parent)?.sync_all()
}

#[cfg(not(unix))]
fn sync_parent_dir(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// Lookup table for the CRC-32 (IEEE 802.3) polynomial, reflected.
const CRC32_TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 {
                0xEDB8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

/// Incremental CRC-32 (IEEE 802.3) checksum.
struct Crc32(u32);

impl Crc32 {
    fn new() -> Self {
        Self(!0)
    }

    fn update(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            let index = usize::from((self.0 as u8) ^ byte);
            self.0 = CRC32_TABLE[index] ^ (self.0 >> 8);
        }
    }

    fn finish(&self) -> u32 {
        !self.0
    }
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = Crc32::new();
    crc.update(bytes);
    crc.finish()
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::error::Error as _;
    use std::time::Duration;

    use super::*;
    use crate::clock::ManualClock;

    /// A directory under the system temp dir that is removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let path = env::temp_dir().join(format!(
                "kvlite-test-{}-{}",
                process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn join(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn new_store() -> (ManualClock, Store<ManualClock>) {
        let clock = ManualClock::new();
        let store = Store::new(clock.clone());
        (clock, store)
    }

    fn load(path: &Path) -> Result<Store<ManualClock>, LoadError> {
        Store::load(path, ManualClock::new())
    }

    /// Returns the bytes of a saved snapshot of a small, varied store.
    fn sample_snapshot(dir: &TempDir) -> Vec<u8> {
        let (_, mut store) = new_store();
        store.set("permanent", b"value".to_vec());
        store.set_with_ttl("ttl", vec![0, 1, 2, 255], Duration::from_secs(5));
        store.set("", Vec::new());
        let path = dir.join("sample");
        store.save(&path).unwrap();
        fs::read(&path).unwrap()
    }

    /// Builds a file with a valid header around an arbitrary body.
    fn file_with_body(entry_count: u64, body: &[u8]) -> Vec<u8> {
        let mut data = encode_header(entry_count, usize_to_u64(body.len()), crc32(body)).to_vec();
        data.extend_from_slice(body);
        data
    }

    fn encode_entry(key: &[u8], value: &[u8], tag: u8) -> Vec<u8> {
        let mut entry = Vec::new();
        entry.extend_from_slice(&usize_to_u64(key.len()).to_le_bytes());
        entry.extend_from_slice(key);
        entry.extend_from_slice(&usize_to_u64(value.len()).to_le_bytes());
        entry.extend_from_slice(value);
        entry.push(tag);
        entry
    }

    fn assert_corrupt(result: Result<Store<ManualClock>, LoadError>, expected: Corruption) {
        match result {
            Err(LoadError::Corrupt(actual)) => assert_eq!(actual, expected),
            other => panic!("expected Corrupt({expected:?}), got {other:?}"),
        }
    }

    #[test]
    fn round_trip_preserves_values() {
        let dir = TempDir::new();
        let path = dir.join("store");
        let (_, mut store) = new_store();
        store.set("a", b"1".to_vec());
        store.set("b", b"2".to_vec());
        store.save(&path).unwrap();

        let loaded = load(&path).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded.get("a"), Some(b"1".to_vec()));
        assert_eq!(loaded.get("b"), Some(b"2".to_vec()));
    }

    #[test]
    fn round_trip_empty_store() {
        let dir = TempDir::new();
        let path = dir.join("store");
        let (_, store) = new_store();
        store.save(&path).unwrap();
        assert!(load(&path).unwrap().is_empty());
    }

    #[test]
    fn permanent_values_stay_permanent_after_load() {
        let dir = TempDir::new();
        let path = dir.join("store");
        let (_, mut store) = new_store();
        store.set("k", b"v".to_vec());
        store.save(&path).unwrap();

        let clock = ManualClock::new();
        let loaded = Store::load(&path, clock.clone()).unwrap();
        clock.advance_millis(u64::MAX / 2);
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn remaining_ttl_is_measured_from_load_time() {
        let dir = TempDir::new();
        let path = dir.join("store");
        let (save_clock, mut store) = new_store();
        save_clock.advance_millis(1_000);
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_secs(10));
        save_clock.advance_millis(4_000);
        store.save(&path).unwrap();

        // The loading clock has an unrelated origin; only the 6 seconds that
        // remained at save time should matter.
        let load_clock = ManualClock::new();
        load_clock.advance_millis(50_000);
        let loaded = Store::load(&path, load_clock.clone()).unwrap();
        load_clock.advance_millis(5_999);
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
        load_clock.advance_millis(1);
        assert_eq!(loaded.get("k"), None);
    }

    #[test]
    fn time_does_not_pass_while_saved() {
        let dir = TempDir::new();
        let path = dir.join("store");
        let (save_clock, mut store) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        store.save(&path).unwrap();
        // Expiring in the original store must not affect the snapshot.
        save_clock.advance_millis(1_000);

        let load_clock = ManualClock::new();
        let loaded = Store::load(&path, load_clock.clone()).unwrap();
        load_clock.advance_millis(9);
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn expired_values_are_not_saved() {
        let dir = TempDir::new();
        let path = dir.join("store");
        let (clock, mut store) = new_store();
        store.set_with_ttl("expired", b"v".to_vec(), Duration::from_millis(10));
        store.set("live", b"v".to_vec());
        clock.advance_millis(10);
        store.save(&path).unwrap();

        let loaded = load(&path).unwrap();
        assert_eq!(loaded.entries.len(), 1);
        assert!(loaded.entries.contains_key("live"));
    }

    #[test]
    fn arbitrary_keys_and_values_round_trip() {
        let dir = TempDir::new();
        let path = dir.join("store");
        let keys = [
            "",
            "line\nbreak",
            "nul\0byte",
            "tab\tsep",
            "🦀 crab",
            "KVLITE\0\0",
            "é",
        ];
        let all_bytes: Vec<u8> = (0..=255).collect();
        let (_, mut store) = new_store();
        for (i, key) in keys.iter().enumerate() {
            let mut value = all_bytes.clone();
            value.rotate_left(i);
            store.set(*key, value);
        }
        store.set("empty value", Vec::new());
        store.save(&path).unwrap();

        let loaded = load(&path).unwrap();
        assert_eq!(loaded.len(), keys.len() + 1);
        for (i, key) in keys.iter().enumerate() {
            let mut value = all_bytes.clone();
            value.rotate_left(i);
            assert_eq!(loaded.get(key), Some(value), "key {key:?}");
        }
        assert_eq!(loaded.get("empty value"), Some(Vec::new()));
    }

    #[test]
    fn save_replaces_existing_file() {
        let dir = TempDir::new();
        let path = dir.join("store");
        fs::write(&path, b"old contents").unwrap();
        let (_, mut store) = new_store();
        store.set("k", b"v".to_vec());
        store.save(&path).unwrap();
        assert_eq!(load(&path).unwrap().get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn save_leaves_no_temporary_files() {
        let dir = TempDir::new();
        let path = dir.join("store");
        let (_, mut store) = new_store();
        store.set("k", b"v".to_vec());
        store.save(&path).unwrap();
        store.save(&path).unwrap();

        let names: Vec<_> = fs::read_dir(&dir.0)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![OsString::from("store")]);
    }

    #[test]
    fn save_to_missing_directory_fails() {
        let dir = TempDir::new();
        let (_, store) = new_store();
        let err = store.save(dir.join("missing").join("store")).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn failed_save_keeps_previous_file() {
        let dir = TempDir::new();
        let path = dir.join("store");
        let (_, mut store) = new_store();
        store.set("k", b"old".to_vec());
        store.save(&path).unwrap();

        // Renaming a file over a non-empty directory fails, so make the
        // target a directory to force a failure at the last step.
        let blocked = dir.join("blocked");
        fs::create_dir(&blocked).unwrap();
        fs::write(blocked.join("child"), b"").unwrap();
        store.set("k", b"new".to_vec());
        assert!(store.save(&blocked).is_err());

        assert_eq!(load(&path).unwrap().get("k"), Some(b"old".to_vec()));
        let names: Vec<_> = fs::read_dir(&dir.0)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 2, "unexpected files: {names:?}");
    }

    #[test]
    fn save_rejects_path_without_file_name() {
        let (_, store) = new_store();
        let err = store.save("/").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn load_missing_file_is_not_found() {
        let dir = TempDir::new();
        assert!(matches!(
            load(&dir.join("missing")),
            Err(LoadError::NotFound)
        ));
    }

    #[test]
    fn load_directory_is_io_error() {
        let dir = TempDir::new();
        let result = load(&dir.0);
        assert!(matches!(result, Err(LoadError::Io(_))), "got {result:?}");
    }

    #[test]
    fn every_truncation_is_reported_as_truncated() {
        let dir = TempDir::new();
        let snapshot = sample_snapshot(&dir);
        let path = dir.join("truncated");
        for len in 0..snapshot.len() {
            fs::write(&path, &snapshot[..len]).unwrap();
            let result = load(&path);
            assert!(
                matches!(result, Err(LoadError::Truncated)),
                "length {len}: got {result:?}"
            );
        }
    }

    #[test]
    fn every_bit_flip_is_reported_as_corrupt() {
        let dir = TempDir::new();
        let snapshot = sample_snapshot(&dir);
        let path = dir.join("flipped");
        for byte in 0..snapshot.len() {
            for bit in 0..8 {
                let mut data = snapshot.clone();
                data[byte] ^= 1 << bit;
                fs::write(&path, &data).unwrap();
                let result = load(&path);
                assert!(
                    matches!(result, Err(LoadError::Corrupt(_))),
                    "byte {byte} bit {bit}: got {result:?}"
                );
            }
        }
    }

    #[test]
    fn trailing_data_is_corrupt() {
        let dir = TempDir::new();
        let mut data = sample_snapshot(&dir);
        data.push(0);
        let path = dir.join("store");
        fs::write(&path, &data).unwrap();
        assert_corrupt(load(&path), Corruption::TrailingData);
    }

    #[test]
    fn unrelated_file_is_bad_magic() {
        let dir = TempDir::new();
        let path = dir.join("store");
        for contents in [&b"x"[..], b"hello, world", &[0; 100]] {
            fs::write(&path, contents).unwrap();
            assert_corrupt(load(&path), Corruption::BadMagic);
        }
    }

    #[test]
    fn unknown_version_is_unsupported() {
        let dir = TempDir::new();
        let path = dir.join("store");
        let mut data = file_with_body(0, &[]);
        data[8..12].copy_from_slice(&2u32.to_le_bytes());
        fs::write(&path, &data).unwrap();
        assert_corrupt(load(&path), Corruption::UnsupportedVersion(2));
    }

    #[test]
    fn checksum_mismatches_are_distinguished() {
        let dir = TempDir::new();
        let path = dir.join("store");
        let snapshot = sample_snapshot(&dir);

        let mut data = snapshot.clone();
        data[12] ^= 1;
        fs::write(&path, &data).unwrap();
        assert_corrupt(load(&path), Corruption::HeaderChecksumMismatch);

        let mut data = snapshot;
        *data.last_mut().unwrap() ^= 1;
        fs::write(&path, &data).unwrap();
        assert_corrupt(load(&path), Corruption::BodyChecksumMismatch);
    }

    #[test]
    fn checksummed_but_invalid_bodies_are_corrupt() {
        let dir = TempDir::new();
        let path = dir.join("store");
        let entry = encode_entry(b"k", b"v", TAG_NO_EXPIRY);
        let cases = [
            (
                file_with_body(1, &encode_entry(&[0xFF], b"v", TAG_NO_EXPIRY)),
                Corruption::InvalidKey,
            ),
            (
                file_with_body(2, &[entry.clone(), entry.clone()].concat()),
                Corruption::DuplicateKey,
            ),
            (
                file_with_body(1, &encode_entry(b"k", b"v", 7)),
                Corruption::MalformedBody,
            ),
            // Tag says a time-to-live follows, but it is missing.
            (
                file_with_body(1, &encode_entry(b"k", b"v", TAG_EXPIRY)),
                Corruption::MalformedBody,
            ),
            // More entries in the body than the header claims.
            (file_with_body(0, &entry), Corruption::MalformedBody),
            // Fewer entries in the body than the header claims.
            (file_with_body(2, &entry), Corruption::MalformedBody),
            (file_with_body(u64::MAX, &entry), Corruption::MalformedBody),
            // Key length points past the end of the body.
            (
                file_with_body(1, &u64::MAX.to_le_bytes()),
                Corruption::MalformedBody,
            ),
        ];
        for (i, (data, expected)) in cases.into_iter().enumerate() {
            fs::write(&path, &data).unwrap();
            let result = load(&path);
            assert!(
                matches!(result, Err(LoadError::Corrupt(actual)) if actual == expected),
                "case {i}: expected {expected:?}, got {result:?}"
            );
        }
    }

    #[test]
    fn errors_display_and_expose_source() {
        let io_error = LoadError::Io(io::Error::other("disk on fire"));
        assert!(io_error.to_string().contains("disk on fire"));
        assert!(io_error.source().is_some());
        assert!(LoadError::NotFound.source().is_none());
        assert_eq!(
            LoadError::Corrupt(Corruption::UnsupportedVersion(9)).to_string(),
            "snapshot file is corrupt: unsupported format version 9"
        );
    }

    #[test]
    fn crc32_matches_standard_check_value() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
