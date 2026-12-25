use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use kvlite::clock::ManualClock;
use kvlite::{PersistError, Store};

/// A unique scratch directory, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kvlite-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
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

fn load(path: &Path) -> Result<Store<ManualClock>, PersistError> {
    Store::load(path, ManualClock::new())
}

/// Saves a small store with a mix of entries and returns the file contents.
fn sample_file(dir: &TempDir) -> (PathBuf, Vec<u8>) {
    let mut store = Store::new(ManualClock::new());
    store.set("alpha", b"one".to_vec());
    store.set_with_ttl("beta", b"two".to_vec(), Duration::from_secs(5));
    let path = dir.file("sample.kv");
    store.save(&path).unwrap();
    let bytes = fs::read(&path).unwrap();
    (path, bytes)
}

#[test]
fn round_trips_arbitrary_keys_and_values() {
    let dir = TempDir::new("round-trip");
    let path = dir.file("store.kv");
    let all_bytes: Vec<u8> = (0..=255).collect();
    let keys = ["", "plain", "with space\nand newline\r\t", "nul\0byte", "ünïcødé 🦀 键", "KVLT"];

    let mut store = Store::new(ManualClock::new());
    for (i, key) in keys.iter().enumerate() {
        let mut value = all_bytes.clone();
        value.rotate_left(i);
        store.set(*key, value);
    }
    store.set("empty-value", Vec::new());
    store.save(&path).unwrap();

    let loaded = load(&path).unwrap();
    assert_eq!(loaded.len(), keys.len() + 1);
    for (i, key) in keys.iter().enumerate() {
        let mut value = all_bytes.clone();
        value.rotate_left(i);
        assert_eq!(loaded.get(key), Some(value), "key {key:?}");
    }
    assert_eq!(loaded.get("empty-value"), Some(Vec::new()));
}

#[test]
fn empty_store_round_trips() {
    let dir = TempDir::new("empty");
    let path = dir.file("store.kv");
    Store::new(ManualClock::new()).save(&path).unwrap();
    assert!(load(&path).unwrap().is_empty());
}

#[test]
fn remaining_ttl_is_measured_from_load() {
    let dir = TempDir::new("ttl");
    let path = dir.file("store.kv");

    let save_clock = ManualClock::new();
    save_clock.advance_millis(50_000);
    let mut store = Store::new(save_clock.clone());
    store.set_with_ttl("k", b"v".to_vec(), Duration::from_secs(15));
    store.set("forever", b"f".to_vec());
    save_clock.advance_millis(5_000); // 10 s remaining
    store.save(&path).unwrap();

    // The loading clock is at a completely different time.
    let load_clock = ManualClock::new();
    load_clock.advance_millis(7);
    let loaded = Store::load(&path, load_clock.clone()).unwrap();

    load_clock.advance_millis(9_999);
    assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
    load_clock.advance_millis(1);
    assert_eq!(loaded.get("k"), None);

    load_clock.advance_millis(u64::MAX / 2);
    assert_eq!(loaded.get("forever"), Some(b"f".to_vec()));
}

#[test]
fn expired_keys_are_not_saved() {
    let dir = TempDir::new("expired");
    let path = dir.file("store.kv");
    let clock = ManualClock::new();
    let mut store = Store::new(clock.clone());
    store.set_with_ttl("gone", b"x".to_vec(), Duration::from_millis(10));
    store.set("kept", b"y".to_vec());
    clock.advance_millis(10);
    store.save(&path).unwrap();

    let loaded = load(&path).unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded.get("gone"), None);
    // Not merely expired on load: the file holds exactly one entry.
    let only_kept = {
        let mut s = Store::new(ManualClock::new());
        s.set("kept", b"y".to_vec());
        s.save(dir.file("expected.kv")).unwrap();
        fs::read(dir.file("expected.kv")).unwrap()
    };
    assert_eq!(fs::read(&path).unwrap(), only_kept);
}

#[test]
fn huge_ttl_survives_round_trip() {
    let dir = TempDir::new("huge-ttl");
    let path = dir.file("store.kv");
    let mut store = Store::new(ManualClock::new());
    store.set_with_ttl("k", b"v".to_vec(), Duration::MAX);
    store.save(&path).unwrap();

    let clock = ManualClock::new();
    clock.advance_millis(1_000);
    let loaded = Store::load(&path, clock.clone()).unwrap();
    clock.advance_millis(u64::MAX / 2);
    assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
}

#[test]
fn save_overwrites_and_leaves_no_temp_file() {
    let dir = TempDir::new("overwrite");
    let path = dir.file("store.kv");
    let mut store = Store::new(ManualClock::new());
    store.set("a", b"1".to_vec());
    store.save(&path).unwrap();
    store.delete("a");
    store.set("b", b"2".to_vec());
    store.save(&path).unwrap();

    let loaded = load(&path).unwrap();
    assert_eq!(loaded.get("a"), None);
    assert_eq!(loaded.get("b"), Some(b"2".to_vec()));
    let names: Vec<_> = fs::read_dir(&dir.0).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, ["store.kv"]);
}

#[test]
fn load_missing_file_is_not_found() {
    let dir = TempDir::new("missing");
    let path = dir.file("nope.kv");
    let err = load(&path).unwrap_err();
    assert!(err.is_not_found());
    assert!(!err.is_io() && !err.is_truncated() && !err.is_corrupted());
    assert_eq!(err.path(), path);
    assert!(err.io_error().is_some());
    assert!(std::error::Error::source(&err).is_some());
}

#[test]
fn load_directory_is_io_error() {
    let dir = TempDir::new("load-dir");
    let err = load(&dir.0).unwrap_err();
    assert!(err.is_io(), "{err}");
    assert!(!err.is_not_found() && !err.is_truncated() && !err.is_corrupted());
}

#[test]
fn save_into_missing_directory_is_not_found() {
    let dir = TempDir::new("save-missing-dir");
    let err = Store::new(ManualClock::new()).save(dir.file("no/such/dir/store.kv")).unwrap_err();
    assert!(err.is_not_found(), "{err}");
}

#[test]
fn save_over_directory_is_io_error() {
    let dir = TempDir::new("save-over-dir");
    let target = dir.file("occupied");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("child"), b"x").unwrap();
    let err = Store::new(ManualClock::new()).save(&target).unwrap_err();
    assert!(err.is_io(), "{err}");
    assert!(target.join("child").exists(), "existing data must be untouched");
    let mut tmp = target.into_os_string();
    tmp.push(".tmp");
    assert!(!Path::new(&tmp).exists(), "temporary file must be cleaned up");
}

#[test]
fn every_truncation_is_reported_as_truncated() {
    let dir = TempDir::new("truncated");
    let (path, bytes) = sample_file(&dir);
    for len in 0..bytes.len() {
        fs::write(&path, &bytes[..len]).unwrap();
        let err = load(&path).unwrap_err();
        assert!(err.is_truncated(), "length {len}: {err}");
    }
}

#[test]
fn every_single_byte_corruption_is_detected() {
    let dir = TempDir::new("bitflip");
    let (path, bytes) = sample_file(&dir);
    for i in 0..bytes.len() {
        let mut damaged = bytes.clone();
        damaged[i] ^= 0x01;
        fs::write(&path, &damaged).unwrap();
        let err = load(&path).unwrap_err();
        // A damaged length field can make the file look short, so either is acceptable.
        assert!(err.is_corrupted() || err.is_truncated(), "byte {i}: {err}");
    }
}

#[test]
fn damaged_value_byte_is_corrupted() {
    let dir = TempDir::new("value-damage");
    let (path, mut bytes) = sample_file(&dir);
    let pos = bytes.windows(3).position(|w| w == b"one").unwrap();
    bytes[pos] = b'O';
    fs::write(&path, &bytes).unwrap();
    let err = load(&path).unwrap_err();
    assert!(err.is_corrupted(), "{err}");
    assert!(err.to_string().contains("checksum"), "{err}");
}

#[test]
fn foreign_file_is_corrupted() {
    let dir = TempDir::new("foreign");
    let path = dir.file("notes.txt");
    fs::write(&path, b"hello, this is not a kvlite file").unwrap();
    let err = load(&path).unwrap_err();
    assert!(err.is_corrupted(), "{err}");
    assert!(err.io_error().is_none());
}

#[test]
fn trailing_data_is_corrupted() {
    let dir = TempDir::new("trailing");
    let (path, mut bytes) = sample_file(&dir);
    bytes.push(0);
    fs::write(&path, &bytes).unwrap();
    assert!(load(&path).unwrap_err().is_corrupted());
}

#[test]
fn huge_declared_length_does_not_allocate_or_panic() {
    let dir = TempDir::new("huge-len");
    let path = dir.file("store.kv");
    let mut bytes = b"KVLT\x01".to_vec();
    bytes.extend_from_slice(&1u64.to_le_bytes());
    bytes.extend_from_slice(&u64::MAX.to_le_bytes()); // key length
    bytes.extend_from_slice(b"abc");
    fs::write(&path, &bytes).unwrap();
    assert!(load(&path).unwrap_err().is_truncated());
}

#[test]
fn error_display_names_file_and_problem() {
    let dir = TempDir::new("display");
    let (path, bytes) = sample_file(&dir);
    fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
    let msg = load(&path).unwrap_err().to_string();
    assert!(msg.contains("sample.kv") && msg.contains("truncated"), "{msg}");
}

#[test]
fn error_is_send_sync() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<PersistError>();
}
