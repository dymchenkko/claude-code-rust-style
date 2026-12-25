//! Saving a [`Store`] to disk and loading it back.
//!
//! # File format (version 1)
//!
//! All integers are little-endian.
//!
//! ```text
//! header (28 bytes)
//!   magic        8 bytes   b"KVLITEDB"
//!   version      u32       1
//!   payload_len  u64       length of the payload in bytes
//!   header_sum   u64       FNV-1a 64 of the 20 bytes above
//! payload (payload_len bytes)
//!   count        u64       number of entries
//!   count times:
//!     key_len    u64
//!     key        key_len bytes, UTF-8
//!     value_len  u64
//!     value      value_len bytes, arbitrary
//!     has_ttl    u8        0 = never expires, 1 = expires
//!     remaining  u64       only if has_ttl == 1: milliseconds left at save time
//! trailer (8 bytes)
//!   payload_sum  u64       FNV-1a 64 of the payload
//! ```
//!
//! Every value is length-prefixed, so keys and values may contain any bytes.
//! Because the header records the payload length and is checksummed on its
//! own, a short file can be told apart from a damaged one: every strict
//! prefix of a valid file is reported as [`LoadError::Truncated`], and any
//! single-byte change as [`LoadError::Corrupt`].
//!
//! The checksums detect accidental damage only. They do not defend against
//! deliberate tampering.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::clock::Clock;
use crate::store::{Entry, Store};

const MAGIC: &[u8; 8] = b"KVLITEDB";
const VERSION: u32 = 1;
const HEADER_LEN: usize = 8 + 4 + 8 + 8;
const TRAILER_LEN: usize = 8;
/// Smallest possible encoded entry: two lengths and a flag.
const MIN_ENTRY_LEN: usize = 8 + 8 + 1;

/// Why [`Store::load`] failed.
#[derive(Debug)]
#[non_exhaustive]
pub enum LoadError {
    /// The file does not exist.
    NotFound,
    /// The file could not be read (permission denied, it is a directory, ...).
    Io(io::Error),
    /// The file ends before the data its header promises, e.g. an
    /// interrupted copy. Also returned for an empty file.
    Truncated,
    /// The file is the right length but its contents are damaged, or it is
    /// not a kvlite file at all.
    Corrupt(&'static str),
    /// The file is a kvlite file from a newer, unsupported format version.
    UnsupportedVersion(u32),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("store file not found"),
            Self::Io(e) => write!(f, "failed to read store file: {e}"),
            Self::Truncated => f.write_str("store file is truncated"),
            Self::Corrupt(why) => write!(f, "store file is corrupt: {why}"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported store file version {v}"),
        }
    }
}

impl std::error::Error for LoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl<C: Clock> Store<C> {
    /// Writes every live key, its value and its remaining time-to-live to
    /// `path`.
    ///
    /// The file is replaced atomically: the data goes to a temporary file in
    /// the same directory, which is flushed to disk and then renamed over
    /// `path`. A crash or error part-way through leaves any previous file
    /// intact.
    pub fn save(&self, path: impl AsRef<Path>) -> io::Result<()> {
        write_atomic(path.as_ref(), &self.encode())
    }

    /// Reads a file written by [`Store::save`] into a new store that uses
    /// `clock`.
    ///
    /// Remaining TTLs restart from the moment of loading: a key saved with
    /// 10 seconds left expires 10 seconds after `load` returns.
    pub fn load(path: impl AsRef<Path>, clock: C) -> Result<Self, LoadError> {
        let bytes = fs::read(path).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => LoadError::NotFound,
            _ => LoadError::Io(e),
        })?;
        let now = clock.now_millis();
        let entries = decode(&bytes, now)?;
        Ok(Self { clock, entries })
    }

    fn encode(&self) -> Vec<u8> {
        let now = self.clock.now_millis();
        let mut live: Vec<(&String, &Entry)> = self
            .entries
            .iter()
            .filter(|(_, e)| e.is_live(now))
            .collect();
        // Sorted so the same contents always produce the same file.
        live.sort_unstable_by(|a, b| a.0.cmp(b.0));

        let mut payload = Vec::new();
        put_u64(&mut payload, live.len() as u64);
        for (key, entry) in live {
            put_u64(&mut payload, key.len() as u64);
            payload.extend_from_slice(key.as_bytes());
            put_u64(&mut payload, entry.value.len() as u64);
            payload.extend_from_slice(&entry.value);
            match entry.expires_at {
                None => payload.push(0),
                Some(at) => {
                    payload.push(1);
                    // Live, so `at > now` and this is at least 1.
                    put_u64(&mut payload, at - now);
                }
            }
        }

        let mut out = Vec::with_capacity(HEADER_LEN + payload.len() + TRAILER_LEN);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        put_u64(&mut out, payload.len() as u64);
        let header_sum = fnv1a64(&out);
        put_u64(&mut out, header_sum);
        out.extend_from_slice(&payload);
        put_u64(&mut out, fnv1a64(&payload));
        out
    }
}

fn decode(bytes: &[u8], now: u64) -> Result<HashMap<String, Entry>, LoadError> {
    // Header.
    let magic_len = bytes.len().min(MAGIC.len());
    if bytes[..magic_len] != MAGIC[..magic_len] {
        return Err(LoadError::Corrupt("not a kvlite store file"));
    }
    if bytes.len() < HEADER_LEN {
        return Err(LoadError::Truncated);
    }
    let (header, rest) = bytes.split_at(HEADER_LEN);
    if fnv1a64(&header[..20]) != read_u64(&header[20..28]) {
        return Err(LoadError::Corrupt("header checksum mismatch"));
    }
    let version = u32::from_le_bytes(header[8..12].try_into().unwrap());
    if version != VERSION {
        return Err(LoadError::UnsupportedVersion(version));
    }
    let payload_len = read_u64(&header[12..20]);

    // Length check, then payload checksum.
    let expected = (payload_len as u128) + TRAILER_LEN as u128;
    match (rest.len() as u128).cmp(&expected) {
        std::cmp::Ordering::Less => return Err(LoadError::Truncated),
        std::cmp::Ordering::Greater => {
            return Err(LoadError::Corrupt("unexpected data after end of store"));
        }
        std::cmp::Ordering::Equal => {}
    }
    let (payload, trailer) = rest.split_at(payload_len as usize);
    if fnv1a64(payload) != read_u64(trailer) {
        return Err(LoadError::Corrupt("payload checksum mismatch"));
    }

    // Entries. The checksum passed, so any inconsistency from here on means
    // the file was written wrongly, which is still reported as corruption.
    let mut r = Reader(payload);
    let count = r.u64()?;
    let cap = usize::try_from(count)
        .unwrap_or(usize::MAX)
        .min(payload.len() / MIN_ENTRY_LEN);
    let mut entries = HashMap::with_capacity(cap);
    for _ in 0..count {
        let key_len = r.len()?;
        let key = String::from_utf8(r.take(key_len)?.to_vec())
            .map_err(|_| LoadError::Corrupt("key is not valid UTF-8"))?;
        let value_len = r.len()?;
        let value = r.take(value_len)?.to_vec();
        let expires_at = match r.take(1)?[0] {
            0 => None,
            1 => Some(now.saturating_add(r.u64()?)),
            _ => return Err(LoadError::Corrupt("invalid expiry flag")),
        };
        if entries.insert(key, Entry { value, expires_at }).is_some() {
            return Err(LoadError::Corrupt("duplicate key"));
        }
    }
    if !r.0.is_empty() {
        return Err(LoadError::Corrupt("payload has data after the last entry"));
    }
    Ok(entries)
}

/// Sequential reader over a checksum-verified payload.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], LoadError> {
        if n > self.0.len() {
            return Err(LoadError::Corrupt("entry extends past end of payload"));
        }
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        Ok(head)
    }

    fn u64(&mut self) -> Result<u64, LoadError> {
        self.take(8).map(read_u64)
    }

    fn len(&mut self) -> Result<usize, LoadError> {
        usize::try_from(self.u64()?).map_err(|_| LoadError::Corrupt("length too large"))
    }
}

fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn read_u64(b: &[u8]) -> u64 {
    u64::from_le_bytes(b.try_into().unwrap())
}

fn fnv1a64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in data {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let mut tmp_name = OsString::from(".");
    tmp_name.push(file_name);
    tmp_name.push(format!(
        ".tmp-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = path.with_file_name(tmp_name);

    let result = (|| {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result?;

    // Make the rename itself durable.
    #[cfg(unix)]
    {
        let dir = match path.parent() {
            Some(d) if !d.as_os_str().is_empty() => d,
            _ => Path::new("."),
        };
        File::open(dir)?.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;
    use std::path::PathBuf;
    use std::time::Duration;

    /// A fresh directory under the system temp dir, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "kvlite-test-{}-{}-{name}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).unwrap();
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

    fn sample() -> (Store<ManualClock>, ManualClock) {
        let clock = ManualClock::new();
        let mut s = Store::new(clock.clone());
        s.set("plain", b"hello".to_vec());
        s.set("", b"empty key".to_vec());
        s.set("empty value", vec![]);
        s.set("ünïcødé 🔑\n\t\0\"quoted\"", (0..=255).collect());
        s.set_with_ttl("ttl", b"t".to_vec(), Duration::from_secs(10));
        (s, clock)
    }

    fn load_bytes(dir: &TempDir, bytes: &[u8]) -> Result<Store<ManualClock>, LoadError> {
        let path = dir.file("db");
        fs::write(&path, bytes).unwrap();
        Store::load(&path, ManualClock::new())
    }

    #[test]
    fn roundtrip_preserves_keys_and_values() {
        let dir = TempDir::new("roundtrip");
        let (s, _) = sample();
        let path = dir.file("db");
        s.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.len(), s.len());
        for key in s.entries.keys() {
            assert_eq!(loaded.get(key), s.get(key), "key {key:?}");
        }
    }

    #[test]
    fn empty_store_roundtrips() {
        let dir = TempDir::new("empty");
        let path = dir.file("db");
        Store::new(ManualClock::new()).save(&path).unwrap();
        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.len(), 0);
    }

    #[test]
    fn remaining_ttl_restarts_at_load_time() {
        let dir = TempDir::new("ttl");
        let path = dir.file("db");
        let clock = ManualClock::new();
        let mut s = Store::new(clock.clone());
        s.set_with_ttl("k", b"v".to_vec(), Duration::from_secs(30));
        s.set("forever", b"f".to_vec());
        clock.advance_millis(20_000); // 10s left
        s.save(&path).unwrap();

        // Load on a clock far ahead of the saving clock.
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
        let path = dir.file("db");
        let clock = ManualClock::new();
        let mut s = Store::new(clock.clone());
        s.set_with_ttl("gone", b"x".to_vec(), Duration::from_secs(1));
        s.set("kept", b"y".to_vec());
        clock.advance_millis(1_000);
        s.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.get("kept"), Some(b"y".to_vec()));
    }

    #[test]
    fn huge_ttl_survives_roundtrip() {
        let dir = TempDir::new("huge");
        let path = dir.file("db");
        let mut s = Store::new(ManualClock::new());
        s.set_with_ttl("k", b"v".to_vec(), Duration::MAX);
        s.save(&path).unwrap();
        let clock = ManualClock::new();
        clock.advance_millis(5);
        let loaded = Store::load(&path, clock.clone()).unwrap();
        clock.advance_millis(u64::MAX / 2);
        assert!(loaded.get("k").is_some());
    }

    #[test]
    fn save_overwrites_and_leaves_no_temp_files() {
        let dir = TempDir::new("overwrite");
        let path = dir.file("db");
        let (mut s, _) = sample();
        s.save(&path).unwrap();
        s.set("plain", b"changed".to_vec());
        s.delete("ttl");
        s.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.get("plain"), Some(b"changed".to_vec()));
        assert_eq!(loaded.get("ttl"), None);
        let names: Vec<_> = fs::read_dir(&dir.0)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![OsString::from("db")]);
    }

    #[test]
    fn save_is_deterministic() {
        let (s, _) = sample();
        assert_eq!(s.encode(), s.encode());
    }

    #[test]
    fn missing_file_is_not_found() {
        let dir = TempDir::new("missing");
        let err = Store::load(dir.file("nope"), ManualClock::new())
            .err()
            .unwrap();
        assert!(matches!(err, LoadError::NotFound), "{err:?}");
    }

    #[test]
    fn unreadable_path_is_io_error() {
        let dir = TempDir::new("io");
        // Reading a directory as a file fails with something other than NotFound.
        let err = Store::load(&dir.0, ManualClock::new()).err().unwrap();
        assert!(matches!(err, LoadError::Io(_)), "{err:?}");
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn save_into_missing_directory_fails() {
        let dir = TempDir::new("savefail");
        let (s, _) = sample();
        assert!(s.save(dir.file("no/such/dir/db")).is_err());
    }

    #[test]
    fn every_truncation_is_reported_as_truncated() {
        let dir = TempDir::new("truncated");
        let (s, _) = sample();
        let bytes = s.encode();
        for n in 0..bytes.len() {
            let err = load_bytes(&dir, &bytes[..n]).err().unwrap();
            assert!(matches!(err, LoadError::Truncated), "prefix {n}: {err:?}");
        }
    }

    #[test]
    fn every_single_byte_change_is_reported_as_corrupt() {
        let dir = TempDir::new("corrupt");
        let (s, _) = sample();
        let bytes = s.encode();
        for i in 0..bytes.len() {
            let mut damaged = bytes.clone();
            damaged[i] ^= 0x01;
            let err = load_bytes(&dir, &damaged).err().unwrap();
            assert!(matches!(err, LoadError::Corrupt(_)), "byte {i}: {err:?}");
        }
    }

    #[test]
    fn trailing_garbage_is_corrupt() {
        let dir = TempDir::new("trailing");
        let (s, _) = sample();
        let mut bytes = s.encode();
        bytes.push(0);
        let err = load_bytes(&dir, &bytes).err().unwrap();
        assert!(matches!(err, LoadError::Corrupt(_)), "{err:?}");
    }

    #[test]
    fn foreign_file_is_corrupt() {
        let dir = TempDir::new("foreign");
        let err = load_bytes(&dir, b"{\"json\": true}").err().unwrap();
        assert!(matches!(err, LoadError::Corrupt(_)), "{err:?}");
    }

    #[test]
    fn newer_version_is_unsupported() {
        let dir = TempDir::new("version");
        let (s, _) = sample();
        let mut bytes = s.encode();
        bytes[8..12].copy_from_slice(&2u32.to_le_bytes());
        let sum = fnv1a64(&bytes[..20]);
        bytes[20..28].copy_from_slice(&sum.to_le_bytes());
        let err = load_bytes(&dir, &bytes).err().unwrap();
        assert!(matches!(err, LoadError::UnsupportedVersion(2)), "{err:?}");
    }

    /// Builds a file with a valid header and checksum around `payload`.
    fn wrap(payload: &[u8]) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&VERSION.to_le_bytes());
        put_u64(&mut out, payload.len() as u64);
        let sum = fnv1a64(&out);
        put_u64(&mut out, sum);
        out.extend_from_slice(payload);
        put_u64(&mut out, fnv1a64(payload));
        out
    }

    #[test]
    fn well_checksummed_but_invalid_payloads_are_corrupt() {
        let dir = TempDir::new("invalid");
        let entry = |key: &[u8], flag: u8| {
            let mut p = Vec::new();
            put_u64(&mut p, key.len() as u64);
            p.extend_from_slice(key);
            put_u64(&mut p, 0);
            p.push(flag);
            p
        };
        let with_count = |count: u64, body: &[u8]| {
            let mut p = Vec::new();
            put_u64(&mut p, count);
            p.extend_from_slice(body);
            p
        };

        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("bad utf-8", with_count(1, &entry(&[0xff, 0xfe], 0))),
            ("bad flag", with_count(1, &entry(b"k", 7))),
            (
                "duplicate",
                with_count(2, &[entry(b"k", 0), entry(b"k", 0)].concat()),
            ),
            ("count too high", with_count(2, &entry(b"k", 0))),
            ("count too low", with_count(0, &entry(b"k", 0))),
            ("huge count", with_count(u64::MAX, &[])),
            ("empty payload", vec![]),
        ];
        for (name, payload) in cases {
            let err = load_bytes(&dir, &wrap(&payload)).err().unwrap();
            assert!(matches!(err, LoadError::Corrupt(_)), "{name}: {err:?}");
        }
    }

    #[test]
    fn errors_display_distinctly() {
        let msgs: Vec<String> = [
            LoadError::NotFound,
            LoadError::Io(io::Error::other("x")),
            LoadError::Truncated,
            LoadError::Corrupt("why"),
            LoadError::UnsupportedVersion(9),
        ]
        .iter()
        .map(ToString::to_string)
        .collect();
        let unique: std::collections::HashSet<_> = msgs.iter().collect();
        assert_eq!(unique.len(), msgs.len());
    }
}
