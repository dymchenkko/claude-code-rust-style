//! Saving a [`Store`] to disk and loading it back.
//!
//! # File format (version 1)
//!
//! All integers are little-endian.
//!
//! ```text
//! header (24 bytes):
//!   magic        8 bytes   b"KVLITE\0\0"
//!   version      u32       1
//!   body_len     u64       number of bytes in `body`
//!   header_crc   u32       CRC-32 of the 20 bytes above
//! body (body_len bytes):
//!   count        u64       number of entries
//!   entry * count:
//!     key_len    u64
//!     key        key_len bytes, UTF-8
//!     value_len  u64
//!     value      value_len bytes, arbitrary
//!     has_ttl    u8        0 = never expires, 1 = expires
//!     ttl_ms     u64       remaining milliseconds (present only if has_ttl == 1)
//! trailer:
//!   body_crc     u32       CRC-32 of `body`
//! ```
//!
//! Because the header records the body length and is itself checksummed, a
//! file that is shorter than its header promises is reported as
//! [`LoadError::Truncated`], while flipped bits anywhere are reported as
//! [`LoadError::Corrupt`].

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::{Entry, Store};
use crate::clock::Clock;

const MAGIC: &[u8; 8] = b"KVLITE\0\0";
const VERSION: u32 = 1;
const HEADER_LEN: usize = 24;
const TRAILER_LEN: usize = 4;

/// Why [`Store::load`] failed.
#[derive(Debug)]
#[non_exhaustive]
pub enum LoadError {
    /// The file does not exist.
    NotFound,
    /// Reading the file failed for a reason other than it not existing
    /// (permissions, it being a directory, a device error, ...).
    Io(io::Error),
    /// The file ends before the data its header declares; typically an
    /// interrupted copy or a partially written file.
    Truncated,
    /// The file is a kvlite file in a format version this build can't read.
    UnsupportedVersion(u32),
    /// The file is not a valid kvlite file: wrong magic bytes, checksum
    /// mismatch, or malformed contents. The string describes what was wrong.
    Corrupt(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::NotFound => f.write_str("store file not found"),
            LoadError::Io(e) => write!(f, "I/O error reading store file: {e}"),
            LoadError::Truncated => f.write_str("store file is truncated"),
            LoadError::UnsupportedVersion(v) => write!(f, "unsupported store file version {v}"),
            LoadError::Corrupt(why) => write!(f, "store file is corrupt: {why}"),
        }
    }
}

impl std::error::Error for LoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LoadError::Io(e) => Some(e),
            _ => None,
        }
    }
}

fn corrupt(why: impl Into<String>) -> LoadError {
    LoadError::Corrupt(why.into())
}

impl<C: Clock> Store<C> {
    /// Writes every live key, its value, and its remaining time-to-live to `path`.
    ///
    /// The write is atomic: data goes to a temporary file in the same
    /// directory, which is flushed to disk and then renamed over `path`. A
    /// crash or error mid-save leaves any previous file at `path` intact.
    pub fn save(&self, path: impl AsRef<Path>) -> io::Result<()> {
        let bytes = self.encode();
        write_atomically(path.as_ref(), &bytes)
    }

    /// Reads a file written by [`Store::save`] into a new store using `clock`.
    ///
    /// Each key's remaining time-to-live counts from the moment of loading: a
    /// key saved with 10 seconds left expires 10 seconds after this returns.
    pub fn load(path: impl AsRef<Path>, clock: C) -> Result<Self, LoadError> {
        let bytes = fs::read(path).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => LoadError::NotFound,
            _ => LoadError::Io(e),
        })?;
        let entries = decode(&bytes)?;

        let mut store = Store::new(clock);
        let now = store.clock.now_millis();
        for (key, value, ttl_ms) in entries {
            let expires_at = ttl_ms.map(|ms| now.saturating_add(ms));
            store.insert(key, value, expires_at);
        }
        Ok(store)
    }

    /// Serializes the live entries into the on-disk format.
    pub(super) fn encode(&self) -> Vec<u8> {
        let now = self.clock.now_millis();
        let live: Vec<(&String, &Entry)> = self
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
                None => body.push(0),
                Some(at) => {
                    body.push(1);
                    // Live entries have `now < at`, so this is at least 1.
                    put_u64(&mut body, at - now);
                }
            }
        }

        let mut out = Vec::with_capacity(HEADER_LEN + body.len() + TRAILER_LEN);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        put_u64(&mut out, body.len() as u64);
        let header_crc = crc32(&out);
        out.extend_from_slice(&header_crc.to_le_bytes());
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc32(&body).to_le_bytes());
        out
    }
}

type Decoded = (String, Vec<u8>, Option<u64>);

fn decode(bytes: &[u8]) -> Result<Vec<Decoded>, LoadError> {
    // Header.
    if bytes.len() < HEADER_LEN {
        // A short file that starts like ours was cut off; anything else isn't ours.
        let n = bytes.len().min(MAGIC.len());
        return Err(if bytes[..n] == MAGIC[..n] {
            LoadError::Truncated
        } else {
            corrupt("not a kvlite file (bad magic)")
        });
    }
    let (header, rest) = bytes.split_at(HEADER_LEN);
    if &header[..8] != MAGIC {
        return Err(corrupt("not a kvlite file (bad magic)"));
    }
    let stored_header_crc = u32::from_le_bytes(header[20..24].try_into().unwrap());
    if crc32(&header[..20]) != stored_header_crc {
        return Err(corrupt("header checksum mismatch"));
    }
    let version = u32::from_le_bytes(header[8..12].try_into().unwrap());
    if version != VERSION {
        return Err(LoadError::UnsupportedVersion(version));
    }
    let body_len = u64::from_le_bytes(header[12..20].try_into().unwrap());

    // Body and trailer.
    let expected_rest = body_len.checked_add(TRAILER_LEN as u64);
    match expected_rest {
        Some(n) if (rest.len() as u64) < n => return Err(LoadError::Truncated),
        Some(n) if (rest.len() as u64) > n => {
            return Err(corrupt("unexpected data after end of store"));
        }
        Some(_) => {}
        None => return Err(corrupt("body length out of range")),
    }
    let (body, trailer) = rest.split_at(body_len as usize);
    let stored_body_crc = u32::from_le_bytes(trailer.try_into().unwrap());
    if crc32(body) != stored_body_crc {
        return Err(corrupt("body checksum mismatch"));
    }

    // Entries. The checksum matched, so any problem here means the file was
    // written wrongly (or forged), which we still report rather than panic on.
    let mut r = Reader { buf: body };
    let count = r.u64()?;
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for _ in 0..count {
        let key_len = r.len()?;
        let key = String::from_utf8(r.bytes(key_len)?.to_vec())
            .map_err(|_| corrupt("key is not valid UTF-8"))?;
        let value_len = r.len()?;
        let value = r.bytes(value_len)?.to_vec();
        let ttl = match r.u8()? {
            0 => None,
            1 => Some(r.u64()?),
            t => return Err(corrupt(format!("invalid TTL flag {t}"))),
        };
        if !seen.insert(key.clone()) {
            return Err(corrupt(format!("duplicate key {key:?}")));
        }
        out.push((key, value, ttl));
    }
    if !r.buf.is_empty() {
        return Err(corrupt("unexpected data after last entry"));
    }
    Ok(out)
}

/// Reads from a checksummed body; running out of bytes means the declared
/// lengths are inconsistent, i.e. corruption rather than truncation.
struct Reader<'a> {
    buf: &'a [u8],
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], LoadError> {
        if n > self.buf.len() {
            return Err(corrupt("entry extends past end of body"));
        }
        let (head, tail) = self.buf.split_at(n);
        self.buf = tail;
        Ok(head)
    }

    fn u8(&mut self) -> Result<u8, LoadError> {
        Ok(self.bytes(1)?[0])
    }

    fn u64(&mut self) -> Result<u64, LoadError> {
        Ok(u64::from_le_bytes(self.bytes(8)?.try_into().unwrap()))
    }

    fn len(&mut self) -> Result<usize, LoadError> {
        usize::try_from(self.u64()?).map_err(|_| corrupt("length out of range"))
    }
}

fn put_u64(buf: &mut Vec<u8>, n: u64) {
    buf.extend_from_slice(&n.to_le_bytes());
}

pub(super) fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut tmp_name = path
        .file_name()
        .map(|n| n.to_os_string())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "save path has no file name"))?;
    tmp_name.push(format!(
        ".tmp.{}.{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp: PathBuf = path.with_file_name(tmp_name);

    let result = (|| {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
        return result;
    }

    // Make the rename itself durable. Best effort: not all platforms allow
    // opening a directory for syncing.
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        let dir = if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        };
        if let Ok(d) = File::open(dir) {
            let _ = d.sync_all();
        }
    }
    Ok(())
}

/// CRC-32 (IEEE 802.3, the one used by zip/gzip/PNG).
fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
                k += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    let mut crc = !0u32;
    for &b in data {
        crc = TABLE[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;
    use std::time::Duration;

    /// A unique scratch directory per test, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("kvlite-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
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

    fn sample_file(dir: &TempDir) -> PathBuf {
        let mut s = Store::new(ManualClock::new());
        s.set("a", b"hello".to_vec());
        s.set_with_ttl("b", vec![0, 255, 10, 13], Duration::from_secs(5));
        let path = dir.file("store.kv");
        s.save(&path).unwrap();
        path
    }

    #[test]
    fn crc32_known_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn round_trip_preserves_values() {
        let dir = TempDir::new("round-trip");
        let path = dir.file("s.kv");
        let mut s = Store::new(ManualClock::new());
        let all_bytes: Vec<u8> = (0..=255).collect();
        s.set("plain", b"v".to_vec());
        s.set("", Vec::new());
        s.set("bytes", all_bytes.clone());
        s.set("ключ 🔑\n\0\"quoted\"", b"unicode key".to_vec());
        s.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.len(), 4);
        assert_eq!(loaded.get("plain"), Some(b"v".to_vec()));
        assert_eq!(loaded.get(""), Some(Vec::new()));
        assert_eq!(loaded.get("bytes"), Some(all_bytes));
        assert_eq!(
            loaded.get("ключ 🔑\n\0\"quoted\""),
            Some(b"unicode key".to_vec())
        );
    }

    #[test]
    fn empty_store_round_trips() {
        let dir = TempDir::new("empty");
        let path = dir.file("s.kv");
        Store::new(ManualClock::new()).save(&path).unwrap();
        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert!(loaded.is_empty());
    }

    #[test]
    fn remaining_ttl_restarts_from_load_time() {
        let dir = TempDir::new("ttl");
        let path = dir.file("s.kv");
        let save_clock = ManualClock::new();
        let mut s = Store::new(save_clock.clone());
        s.set_with_ttl("k", b"v".to_vec(), Duration::from_secs(30));
        s.set("forever", b"f".to_vec());
        save_clock.advance_millis(20_000); // 10s left
        s.save(&path).unwrap();

        // The loading clock is at an unrelated time.
        let load_clock = ManualClock::new();
        load_clock.advance_millis(1_000_000);
        let loaded = Store::load(&path, load_clock.clone()).unwrap();
        load_clock.advance_millis(9_999);
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
        load_clock.advance_millis(1);
        assert_eq!(loaded.get("k"), None);
        load_clock.advance_millis(u64::MAX / 4);
        assert_eq!(loaded.get("forever"), Some(b"f".to_vec()));
    }

    #[test]
    fn expired_keys_are_not_saved() {
        let dir = TempDir::new("expired");
        let path = dir.file("s.kv");
        let clock = ManualClock::new();
        let mut s = Store::new(clock.clone());
        s.set_with_ttl("gone", b"x".to_vec(), Duration::from_millis(5));
        s.set("kept", b"y".to_vec());
        clock.advance_millis(5);
        s.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded.get("gone"), None);
    }

    #[test]
    fn save_overwrites_and_leaves_no_temp_files() {
        let dir = TempDir::new("overwrite");
        let path = dir.file("s.kv");
        let mut s = Store::new(ManualClock::new());
        s.set("a", b"1".to_vec());
        s.save(&path).unwrap();
        s.set("a", b"2".to_vec());
        s.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.get("a"), Some(b"2".to_vec()));
        let names: Vec<_> = fs::read_dir(&dir.0)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("s.kv")]);
    }

    #[test]
    fn save_into_missing_directory_fails() {
        let dir = TempDir::new("save-missing-dir");
        let s = Store::new(ManualClock::new());
        let err = s.save(dir.file("no/such/dir/s.kv")).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn missing_file_is_not_found() {
        let dir = TempDir::new("missing");
        let err = Store::load(dir.file("nope.kv"), ManualClock::new())
            .err()
            .unwrap();
        assert!(matches!(err, LoadError::NotFound), "{err:?}");
    }

    #[test]
    fn directory_is_io_error() {
        let dir = TempDir::new("is-dir");
        let err = Store::load(&dir.0, ManualClock::new()).err().unwrap();
        assert!(matches!(err, LoadError::Io(_)), "{err:?}");
    }

    #[test]
    fn every_truncation_is_detected() {
        let dir = TempDir::new("truncated");
        let path = sample_file(&dir);
        let full = fs::read(&path).unwrap();
        for len in 0..full.len() {
            fs::write(&path, &full[..len]).unwrap();
            let err = Store::load(&path, ManualClock::new()).err().unwrap();
            assert!(matches!(err, LoadError::Truncated), "len {len}: {err:?}");
        }
    }

    #[test]
    fn every_single_byte_corruption_is_detected() {
        let dir = TempDir::new("corrupt");
        let path = sample_file(&dir);
        let full = fs::read(&path).unwrap();
        for i in 0..full.len() {
            let mut bad = full.clone();
            bad[i] ^= 0x01;
            fs::write(&path, &bad).unwrap();
            let err = Store::load(&path, ManualClock::new()).err().unwrap();
            assert!(matches!(err, LoadError::Corrupt(_)), "byte {i}: {err:?}");
        }
    }

    #[test]
    fn trailing_garbage_is_corrupt() {
        let dir = TempDir::new("trailing");
        let path = sample_file(&dir);
        let mut bytes = fs::read(&path).unwrap();
        bytes.push(0);
        fs::write(&path, &bytes).unwrap();
        let err = Store::load(&path, ManualClock::new()).err().unwrap();
        assert!(matches!(err, LoadError::Corrupt(_)), "{err:?}");
    }

    #[test]
    fn foreign_file_is_corrupt() {
        let dir = TempDir::new("foreign");
        let path = dir.file("s.kv");
        for content in [&b"hello"[..], b"this is a plain text file, not a store"] {
            fs::write(&path, content).unwrap();
            let err = Store::load(&path, ManualClock::new()).err().unwrap();
            assert!(matches!(err, LoadError::Corrupt(_)), "{err:?}");
        }
    }

    /// Builds a file with a valid header and checksums around `body`.
    fn forge(version: u32, body: &[u8]) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&version.to_le_bytes());
        put_u64(&mut out, body.len() as u64);
        let crc = crc32(&out);
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(&crc32(body).to_le_bytes());
        out
    }

    fn load_bytes(name: &str, bytes: &[u8]) -> LoadError {
        let dir = TempDir::new(name);
        let path = dir.file("s.kv");
        fs::write(&path, bytes).unwrap();
        Store::load(&path, ManualClock::new()).err().unwrap()
    }

    #[test]
    fn future_version_is_unsupported() {
        let err = load_bytes("version", &forge(2, &0u64.to_le_bytes()));
        assert!(matches!(err, LoadError::UnsupportedVersion(2)), "{err:?}");
    }

    #[test]
    fn malformed_body_with_valid_checksums_is_corrupt() {
        let entry = |key: &[u8], flag: u8| {
            let mut b = Vec::new();
            put_u64(&mut b, key.len() as u64);
            b.extend_from_slice(key);
            put_u64(&mut b, 0);
            b.push(flag);
            b
        };
        let with_count = |count: u64, entries: &[Vec<u8>]| {
            let mut b = count.to_le_bytes().to_vec();
            for e in entries {
                b.extend_from_slice(e);
            }
            b
        };
        let cases: [(&str, Vec<u8>); 5] = [
            ("bad-utf8", with_count(1, &[entry(&[0xFF, 0xFE], 0)])),
            ("bad-flag", with_count(1, &[entry(b"k", 7)])),
            ("dup-key", with_count(2, &[entry(b"k", 0), entry(b"k", 0)])),
            ("count-too-high", with_count(u64::MAX, &[entry(b"k", 0)])),
            ("count-too-low", with_count(0, &[entry(b"k", 0)])),
        ];
        for (name, body) in cases {
            let err = load_bytes(name, &forge(VERSION, &body));
            assert!(matches!(err, LoadError::Corrupt(_)), "{name}: {err:?}");
        }
    }

    #[test]
    fn errors_display_and_expose_source() {
        use std::error::Error;
        let io = LoadError::Io(io::Error::other("disk on fire"));
        assert!(io.to_string().contains("disk on fire"));
        assert!(io.source().is_some());
        assert!(LoadError::Truncated.source().is_none());
        assert!(
            LoadError::Corrupt("x".into())
                .to_string()
                .contains("corrupt")
        );
    }

    #[test]
    fn loaded_store_is_fully_usable() {
        let dir = TempDir::new("usable");
        let path = sample_file(&dir);
        let mut loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert!(loaded.delete("a"));
        loaded.set("c", b"new".to_vec());
        assert_eq!(loaded.len(), 2);
    }
}
