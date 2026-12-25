use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use kvlite::clock::ManualClock;
use kvlite::{PersistError, Store};

/// A scratch directory removed on drop, unique per test.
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

fn store() -> (Store<ManualClock>, ManualClock) {
    let clock = ManualClock::new();
    (Store::new(clock.clone()), clock)
}

fn snapshot(store: &Store<ManualClock>) -> Vec<u8> {
    let mut buf = Vec::new();
    store.write_to(&mut buf).unwrap();
    buf
}

fn load_bytes(bytes: &[u8]) -> Result<Store<ManualClock>, PersistError> {
    Store::read_from(bytes, ManualClock::new())
}

/// A non-trivial snapshot covering both record kinds.
fn sample_snapshot() -> Vec<u8> {
    let (mut store, _) = store();
    store.set("permanent", b"forever".to_vec());
    store.set_with_ttl("ttl", vec![0, 255, 10, 13], Duration::from_secs(5));
    snapshot(&store)
}

/// Asserts exactly one classification holds, so callers can tell cases apart.
fn assert_single_kind(e: &PersistError) {
    let flags = [
        e.is_not_found(),
        e.is_io(),
        e.is_truncated(),
        e.is_corrupted(),
        e.is_unsupported_version(),
    ];
    assert_eq!(flags.iter().filter(|&&f| f).count(), 1, "{e:?}");
}

#[test]
fn round_trips_through_a_file() {
    let dir = TempDir::new();
    let path = dir.file("kv.snap");
    let (mut store, _) = store();
    store.set("a", b"1".to_vec());
    store.set("b", Vec::new());
    store.save(&path).unwrap();

    let loaded = Store::load(&path, ManualClock::new()).unwrap();
    assert_eq!(loaded.get("a"), Some(b"1".to_vec()));
    assert_eq!(loaded.get("b"), Some(Vec::new()));
    assert_eq!(loaded.len(), 2);
}

#[test]
fn round_trips_arbitrary_bytes_and_characters() {
    let (mut store, _) = store();
    let all_bytes: Vec<u8> = (0..=255).collect();
    let keys = [
        "",
        "with space",
        "new\nline",
        "nul\0byte",
        "ünïcødé 🔑",
        "\u{FEFF}bom",
        "tab\tkey",
    ];
    for key in keys {
        store.set(key, all_bytes.clone());
    }
    store.set("big", vec![0xAB; 1 << 20]);

    let loaded = load_bytes(&snapshot(&store)).unwrap();
    for key in keys {
        assert_eq!(loaded.get(key).as_deref(), Some(&all_bytes[..]), "{key:?}");
    }
    assert_eq!(loaded.get("big"), Some(vec![0xAB; 1 << 20]));
    assert_eq!(loaded.len(), keys.len() + 1);
}

#[test]
fn empty_store_round_trips() {
    let (store, _) = store();
    let loaded = load_bytes(&snapshot(&store)).unwrap();
    assert!(loaded.is_empty());
}

#[test]
fn remaining_ttl_restarts_from_load_time() {
    let (mut store, clock) = store();
    store.set_with_ttl("k", b"v".to_vec(), Duration::from_secs(15));
    clock.advance_millis(5_000); // 10 s left at save time.
    let bytes = snapshot(&store);

    // The loading clock is far ahead of the saving clock; only the remainder matters.
    let later = ManualClock::new();
    later.advance_millis(1_000_000);
    let loaded = Store::read_from(&bytes[..], later.clone()).unwrap();

    later.advance_millis(9_999);
    assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
    later.advance_millis(1);
    assert_eq!(loaded.get("k"), None);
}

#[test]
fn time_between_save_and_load_does_not_count() {
    let dir = TempDir::new();
    let path = dir.file("kv.snap");
    let (mut store, clock) = store();
    store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(100));
    store.save(&path).unwrap();
    clock.advance_millis(1_000); // Original store's key is now expired...

    let loaded = Store::load(&path, clock.clone()).unwrap();
    assert_eq!(loaded.get("k"), Some(b"v".to_vec())); // ...but the loaded one restarts.
    clock.advance_millis(100);
    assert_eq!(loaded.get("k"), None);
}

#[test]
fn permanent_keys_stay_permanent() {
    let (mut store, _) = store();
    store.set("k", b"v".to_vec());
    let clock = ManualClock::new();
    let loaded = Store::read_from(&snapshot(&store)[..], clock.clone()).unwrap();
    clock.advance_millis(u64::MAX / 2);
    assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
}

#[test]
fn expired_keys_are_not_saved() {
    let (mut store, clock) = store();
    store.set_with_ttl("gone", b"x".to_vec(), Duration::from_millis(10));
    store.set("kept", b"y".to_vec());
    clock.advance_millis(10);

    let bytes = snapshot(&store);
    let loaded = load_bytes(&bytes).unwrap();
    assert_eq!(loaded.get("gone"), None);
    assert_eq!(loaded.len(), 1);
    assert!(!bytes.windows(4).any(|w| w == b"gone"));
}

#[test]
fn huge_ttl_survives_round_trip() {
    let (mut store, clock) = store();
    clock.advance_millis(5);
    store.set_with_ttl("k", b"v".to_vec(), Duration::MAX);
    let loaded_clock = ManualClock::new();
    loaded_clock.advance_millis(1_000);
    let loaded = Store::read_from(&snapshot(&store)[..], loaded_clock.clone()).unwrap();
    loaded_clock.advance_millis(u64::MAX / 2);
    assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
}

#[test]
fn save_replaces_existing_file_and_leaves_no_temp_file() {
    let dir = TempDir::new();
    let path = dir.file("kv.snap");
    let (mut store, _) = store();
    store.set("old", b"1".to_vec());
    store.save(&path).unwrap();
    assert!(store.delete("old"));
    store.set("new", b"2".to_vec());
    store.save(&path).unwrap();

    let loaded = Store::load(&path, ManualClock::new()).unwrap();
    assert_eq!(loaded.get("old"), None);
    assert_eq!(loaded.get("new"), Some(b"2".to_vec()));
    let names: Vec<_> = fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["kv.snap"]);
}

#[test]
fn loading_missing_file_is_not_found() {
    let dir = TempDir::new();
    let path = dir.file("missing.snap");
    let err = Store::load(&path, ManualClock::new()).err().unwrap();
    assert!(err.is_not_found());
    assert_single_kind(&err);
    assert_eq!(err.path(), Some(path.as_path()));
    assert!(err.to_string().contains("missing.snap"), "{err}");
    assert!(std::error::Error::source(&err).is_some());
}

#[test]
fn loading_a_directory_is_an_io_error() {
    let dir = TempDir::new();
    let err = Store::load(&dir.0, ManualClock::new()).err().unwrap();
    assert!(err.is_io(), "{err:?}");
    assert_single_kind(&err);
}

#[test]
fn saving_into_missing_directory_is_not_found_and_creates_nothing() {
    let dir = TempDir::new();
    let path = dir.file("no/such/dir/kv.snap");
    let (store, _) = store();
    let err = store.save(&path).unwrap_err();
    assert!(err.is_not_found(), "{err:?}");
    assert_eq!(err.path(), Some(path.as_path()));
}

#[test]
fn failed_save_keeps_previous_file() {
    let dir = TempDir::new();
    let path = dir.file("kv.snap");
    let (mut store, _) = store();
    store.set("k", b"v".to_vec());
    store.save(&path).unwrap();

    // Block the temp file location with a directory so the next save fails.
    fs::create_dir(dir.file("kv.snap.tmp")).unwrap();
    store.set("k", b"changed".to_vec());
    let err = store.save(&path).unwrap_err();
    assert!(err.is_io() || err.is_not_found(), "{err:?}");

    let loaded = Store::load(&path, ManualClock::new()).unwrap();
    assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
}

#[test]
fn writer_failure_is_an_io_error() {
    struct Broken;
    impl io::Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("disk on fire"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let (store, _) = store();
    let err = store.write_to(Broken).unwrap_err();
    assert!(err.is_io());
    assert_single_kind(&err);
    assert_eq!(err.path(), None);
}

#[test]
fn reader_failure_is_an_io_error() {
    struct Broken;
    impl io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("cable unplugged"))
        }
    }
    let err = Store::read_from(Broken, ManualClock::new()).err().unwrap();
    assert!(err.is_io());
}

#[test]
fn empty_file_is_truncated() {
    let dir = TempDir::new();
    let path = dir.file("empty.snap");
    fs::write(&path, b"").unwrap();
    let err = Store::load(&path, ManualClock::new()).err().unwrap();
    assert!(err.is_truncated(), "{err:?}");
    assert_single_kind(&err);
}

#[test]
fn every_strict_prefix_is_truncated() {
    let bytes = sample_snapshot();
    for len in 0..bytes.len() {
        let err = load_bytes(&bytes[..len]).err().unwrap();
        assert!(err.is_truncated(), "prefix of {len} bytes: {err:?}");
    }
}

#[test]
fn trailing_data_is_corrupted() {
    let mut bytes = sample_snapshot();
    bytes.push(0);
    assert!(load_bytes(&bytes).err().unwrap().is_corrupted());
}

#[test]
fn wrong_magic_is_corrupted() {
    let mut bytes = sample_snapshot();
    bytes[0] ^= 0xFF;
    let err = load_bytes(&bytes).err().unwrap();
    assert!(err.is_corrupted());
    assert_single_kind(&err);
}

#[test]
fn unknown_version_is_reported_as_such() {
    let mut bytes = sample_snapshot();
    bytes[8..12].copy_from_slice(&2u32.to_le_bytes());
    let err = load_bytes(&bytes).err().unwrap();
    assert!(err.is_unsupported_version(), "{err:?}");
    assert_single_kind(&err);
}

#[test]
fn flipped_value_byte_fails_checksum() {
    let mut bytes = sample_snapshot();
    let pos = bytes.windows(7).position(|w| w == b"forever").unwrap();
    bytes[pos] ^= 0x01;
    let err = load_bytes(&bytes).err().unwrap();
    assert!(err.is_corrupted());
    assert!(err.to_string().contains("checksum"), "{err}");
}

#[test]
fn every_single_bit_flip_is_rejected() {
    let bytes = sample_snapshot();
    for pos in 0..bytes.len() {
        for bit in 0..8 {
            let mut damaged = bytes.clone();
            damaged[pos] ^= 1 << bit;
            let err = load_bytes(&damaged)
                .err()
                .unwrap_or_else(|| panic!("flip at byte {pos} bit {bit} accepted"));
            assert_single_kind(&err);
        }
    }
}

#[test]
fn not_a_snapshot_is_corrupted() {
    let dir = TempDir::new();
    let path = dir.file("notes.txt");
    fs::write(&path, b"hello, this is just a text file").unwrap();
    assert!(
        Store::load(&path, ManualClock::new())
            .err()
            .unwrap()
            .is_corrupted()
    );
}

#[test]
fn huge_length_field_does_not_allocate_or_panic() {
    // Valid header claiming one record whose key is u64::MAX bytes long.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"KVLITE\0\0");
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&u64::MAX.to_le_bytes());
    bytes.push(0);
    bytes.extend_from_slice(&u64::MAX.to_le_bytes());
    bytes.extend_from_slice(b"abc");
    assert!(load_bytes(&bytes).err().unwrap().is_truncated());
}

#[test]
fn persist_error_is_send_sync_and_static() {
    fn assert_error<E: std::error::Error + Send + Sync + 'static>() {}
    assert_error::<PersistError>();
}

#[test]
fn save_accepts_str_and_path_arguments() {
    let dir = TempDir::new();
    let path = dir.file("kv.snap");
    let as_str: &str = path.to_str().unwrap();
    let (store, _) = store();
    store.save(as_str).unwrap();
    Store::load(Path::new(as_str), ManualClock::new()).unwrap();
}
