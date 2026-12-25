use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use kvlite::clock::ManualClock;
use kvlite::{PersistError, Store};

/// A fresh directory under the system temp dir, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("kvlite-test-{}-{n}", std::process::id()));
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

/// Saves a small store with one TTL entry and returns the file's bytes.
fn sample_file(dir: &TempDir) -> (PathBuf, Vec<u8>) {
    let path = dir.file("sample.kvlite");
    let mut store = Store::new(ManualClock::new());
    store.set("a", b"one");
    store.set_with_ttl("b", b"two", Duration::from_secs(5));
    store.save(&path).unwrap();
    let bytes = fs::read(&path).unwrap();
    (path, bytes)
}

/// Returns which single kind the error reports, checking that exactly one is set.
fn kind(err: &PersistError) -> &'static str {
    let kinds = [
        (err.is_not_found(), "not_found"),
        (err.is_io(), "io"),
        (err.is_truncated(), "truncated"),
        (err.is_corrupt(), "corrupt"),
        (err.is_unsupported_version(), "unsupported_version"),
    ];
    let set: Vec<_> = kinds
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, k)| *k)
        .collect();
    assert_eq!(
        set.len(),
        1,
        "expected exactly one kind, got {set:?} for {err}"
    );
    set[0]
}

#[test]
fn round_trips_arbitrary_keys_and_values() {
    let dir = TempDir::new();
    let path = dir.file("store.kvlite");
    let all_bytes: Vec<u8> = (0..=255).collect();
    let keys = [
        "",
        "plain",
        "with\nnewline",
        "nul\0inside",
        "tab\t=:,",
        "ключ",
        "🔑🗝️",
        "\u{feff}bom",
    ];

    let mut store = Store::new(ManualClock::new());
    for (i, key) in keys.iter().enumerate() {
        let mut value = all_bytes.clone();
        value.rotate_left(i);
        store.set(*key, value);
    }
    store.set("empty-value", Vec::new());
    store.set("big", vec![0xAB; 1 << 20]);
    store.save(&path).unwrap();

    let loaded = load(&path).unwrap();
    assert_eq!(loaded.len(), keys.len() + 2);
    for (i, key) in keys.iter().enumerate() {
        let mut value = all_bytes.clone();
        value.rotate_left(i);
        assert_eq!(loaded.get(key), Some(value), "key {key:?}");
    }
    assert_eq!(loaded.get("empty-value"), Some(Vec::new()));
    assert_eq!(loaded.get("big"), Some(vec![0xAB; 1 << 20]));
}

#[test]
fn empty_store_round_trips() {
    let dir = TempDir::new();
    let path = dir.file("empty.kvlite");
    Store::new(ManualClock::new()).save(&path).unwrap();
    assert!(load(&path).unwrap().is_empty());
}

#[test]
fn remaining_ttl_is_counted_from_load_time() {
    let dir = TempDir::new();
    let path = dir.file("ttl.kvlite");

    let save_clock = ManualClock::new();
    let mut store = Store::new(save_clock.clone());
    store.set_with_ttl("k", b"v", Duration::from_secs(14));
    save_clock.advance_millis(4_000);
    store.save(&path).unwrap(); // 10 s left

    // The loading clock reads a very different absolute time.
    let load_clock = ManualClock::new();
    load_clock.advance_millis(1_000_000_000);
    let loaded = Store::load(&path, load_clock.clone()).unwrap();

    load_clock.advance_millis(9_999);
    assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
    load_clock.advance_millis(1);
    assert_eq!(loaded.get("k"), None);
}

#[test]
fn keys_without_ttl_never_expire_after_load() {
    let dir = TempDir::new();
    let path = dir.file("forever.kvlite");
    let mut store = Store::new(ManualClock::new());
    store.set("k", b"v");
    store.save(&path).unwrap();

    let clock = ManualClock::new();
    let loaded = Store::load(&path, clock.clone()).unwrap();
    clock.advance_millis(u64::MAX / 2);
    assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
}

#[test]
fn expired_keys_are_not_saved() {
    let dir = TempDir::new();
    let path = dir.file("expired.kvlite");
    let clock = ManualClock::new();
    let mut store = Store::new(clock.clone());
    store.set_with_ttl("gone", b"v", Duration::from_millis(10));
    store.set("kept", b"v");
    clock.advance_millis(10);
    store.save(&path).unwrap();

    let bytes = fs::read(&path).unwrap();
    assert!(!bytes.windows(4).any(|w| w == b"gone"));
    let loaded = load(&path).unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded.get("kept"), Some(b"v".to_vec()));
}

#[test]
fn save_replaces_existing_file_and_leaves_no_temp_file() {
    let dir = TempDir::new();
    let path = dir.file("store.kvlite");
    let mut store = Store::new(ManualClock::new());
    store.set("old", b"1");
    store.save(&path).unwrap();

    let mut store = Store::new(ManualClock::new());
    store.set("new", b"2");
    store.save(&path).unwrap();

    let loaded = load(&path).unwrap();
    assert_eq!(loaded.get("old"), None);
    assert_eq!(loaded.get("new"), Some(b"2".to_vec()));
    let names: Vec<_> = fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["store.kvlite"]);
}

#[test]
fn missing_file_is_not_found() {
    let dir = TempDir::new();
    let path = dir.file("missing.kvlite");
    let err = load(&path).err().unwrap();
    assert_eq!(kind(&err), "not_found");
    assert_eq!(err.path(), path);
    assert!(err.io_error().is_some());
    assert!(std::error::Error::source(&err).is_some());
    assert!(err.to_string().contains("missing.kvlite"));
}

#[test]
fn saving_into_missing_directory_is_not_found() {
    let dir = TempDir::new();
    let err = Store::new(ManualClock::new())
        .save(dir.file("no-such-dir").join("store.kvlite"))
        .unwrap_err();
    assert_eq!(kind(&err), "not_found");
}

#[test]
fn loading_a_directory_is_io_error() {
    let dir = TempDir::new();
    let err = load(&dir.0).err().unwrap();
    assert_eq!(kind(&err), "io");
    assert!(err.io_error().is_some());
}

#[test]
fn saving_over_a_directory_is_io_error_and_cleans_up() {
    let dir = TempDir::new();
    let target = dir.file("taken");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("child"), b"x").unwrap();

    let err = Store::new(ManualClock::new()).save(&target).unwrap_err();
    assert_eq!(kind(&err), "io");
    let names: Vec<_> = fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["taken"]);
}

#[test]
fn every_truncation_is_reported_as_truncated() {
    let dir = TempDir::new();
    let (path, bytes) = sample_file(&dir);
    for len in 0..bytes.len() {
        fs::write(&path, &bytes[..len]).unwrap();
        let err = load(&path).err().unwrap();
        assert_eq!(kind(&err), "truncated", "prefix of {len} bytes: {err}");
    }
}

#[test]
fn every_single_byte_corruption_is_detected() {
    let dir = TempDir::new();
    let (path, bytes) = sample_file(&dir);
    for i in 0..bytes.len() {
        let mut damaged = bytes.clone();
        damaged[i] ^= 0x01;
        fs::write(&path, &damaged).unwrap();
        let err = load(&path).err().unwrap();
        let expected: &[&str] = match i {
            6..8 => &["unsupported_version"],
            // Body length: a larger value looks like truncation, a smaller one like trailing data.
            8..16 => &["truncated", "corrupt"],
            _ => &["corrupt"],
        };
        assert!(expected.contains(&kind(&err)), "flipped byte {i}: {err}");
    }
}

#[test]
fn trailing_data_is_corrupt() {
    let dir = TempDir::new();
    let (path, mut bytes) = sample_file(&dir);
    bytes.push(0);
    fs::write(&path, &bytes).unwrap();
    assert_eq!(kind(&load(&path).err().unwrap()), "corrupt");
}

#[test]
fn foreign_file_is_corrupt() {
    let dir = TempDir::new();
    let path = dir.file("notes.txt");
    fs::write(&path, b"key=value\nother=thing\n").unwrap();
    assert_eq!(kind(&load(&path).err().unwrap()), "corrupt");

    fs::write(&path, b"x").unwrap();
    assert_eq!(kind(&load(&path).err().unwrap()), "corrupt");
}

#[test]
fn newer_format_version_is_unsupported() {
    let dir = TempDir::new();
    let (path, mut bytes) = sample_file(&dir);
    bytes[6..8].copy_from_slice(&2u16.to_le_bytes());
    fs::write(&path, &bytes).unwrap();
    let err = load(&path).err().unwrap();
    assert_eq!(kind(&err), "unsupported_version");
    assert!(err.io_error().is_none());
}
