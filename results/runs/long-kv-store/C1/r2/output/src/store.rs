//! An in-memory key-value store with optional per-key expiry.

use std::collections::HashMap;
use std::collections::hash_map;
use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use crate::batch::{ApplyError, Batch, Op};
use crate::clock::Clock;
use crate::persist::{self, LoadError, Record};

/// A stored value and the time at which it stops being visible.
#[derive(Debug, Clone)]
struct Entry {
    value: Vec<u8>,
    /// Clock time in milliseconds at which the entry expires, or `None` if it
    /// never expires.
    expires_at_millis: Option<u64>,
}

impl Entry {
    fn is_live(&self, now_millis: u64) -> bool {
        self.expires_at_millis
            .is_none_or(|expires_at| now_millis < expires_at)
    }
}

/// An in-memory map from string keys to byte values, where each value may
/// carry a time-to-live.
///
/// Expired entries are never returned or counted. They are dropped from
/// memory when their key is set again or deleted.
#[derive(Debug)]
pub struct Store<C: Clock> {
    clock: C,
    entries: HashMap<String, Entry>,
}

impl<C: Clock> Store<C> {
    /// Creates an empty store that reads the current time from `clock`.
    pub fn new(clock: C) -> Self {
        Self {
            clock,
            entries: HashMap::new(),
        }
    }

    /// Stores `value` under `key` with no expiry, replacing any existing value
    /// and expiry.
    pub fn set(&mut self, key: impl Into<String>, value: Vec<u8>) {
        self.insert(key.into(), value, None);
    }

    /// Stores `value` under `key` so that it expires `ttl` from now, replacing
    /// any existing value and expiry.
    ///
    /// The clock has millisecond resolution, so a `ttl` with a sub-millisecond
    /// part is rounded up to the next whole millisecond. A zero `ttl` stores a
    /// value that is already expired. A `ttl` too large to represent is treated
    /// as never expiring.
    pub fn set_with_ttl(&mut self, key: impl Into<String>, value: Vec<u8>, ttl: Duration) {
        let expires_at_millis = ttl_to_millis(ttl)
            .and_then(|ttl_millis| self.clock.now_millis().checked_add(ttl_millis));
        self.insert(key.into(), value, expires_at_millis);
    }

    /// Returns a copy of the value stored under `key`, or `None` if the key is
    /// missing or its value has expired.
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let now_millis = self.clock.now_millis();
        self.entries
            .get(key)
            .filter(|entry| entry.is_live(now_millis))
            .map(|entry| entry.value.clone())
    }

    /// Removes `key` from the store. Returns `true` if it held a live
    /// (unexpired) value.
    pub fn delete(&mut self, key: &str) -> bool {
        let now_millis = self.clock.now_millis();
        self.entries
            .remove(key)
            .is_some_and(|entry| entry.is_live(now_millis))
    }

    /// Returns the number of live (unexpired) keys.
    ///
    /// This scans every entry, so it takes time linear in the number of stored
    /// entries, including expired ones not yet removed.
    pub fn len(&self) -> usize {
        let now_millis = self.clock.now_millis();
        self.entries
            .values()
            .filter(|entry| entry.is_live(now_millis))
            .count()
    }

    /// Returns `true` if the store holds no live keys.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Writes every live key, its value, and its remaining time-to-live to
    /// the file at `path`, replacing the file if it exists.
    ///
    /// The file is replaced atomically: if writing fails or the process
    /// crashes, `path` holds either its previous contents or the complete new
    /// snapshot. Remaining time-to-live is measured at a single instant for
    /// all keys.
    ///
    /// # Errors
    ///
    /// Returns any I/O error from creating, writing, syncing, or renaming the
    /// file, for example if the parent directory does not exist.
    pub fn save(&self, path: impl AsRef<Path>) -> io::Result<()> {
        let now_millis = self.clock.now_millis();
        let mut records: Vec<Record<&str, &[u8]>> = self
            .entries
            .iter()
            .filter_map(|(key, entry)| {
                let remaining_millis = match entry.expires_at_millis {
                    None => None,
                    Some(expires_at) if now_millis < expires_at => Some(expires_at - now_millis),
                    Some(_) => return None,
                };
                Some(Record {
                    key: key.as_str(),
                    value: entry.value.as_slice(),
                    remaining_millis,
                })
            })
            .collect();
        // Sorting makes the file contents deterministic.
        records.sort_unstable_by_key(|record| record.key);
        persist::write_atomically(path.as_ref(), &persist::encode(&records))
    }

    /// Creates a store from a file written by [`save`](Self::save), reading
    /// the current time from `clock`.
    ///
    /// Each key's saved remaining time-to-live starts counting from when it
    /// is loaded: a key saved with 10 seconds left expires 10 seconds after
    /// this call, as measured by `clock`.
    ///
    /// # Errors
    ///
    /// Returns [`LoadError::NotFound`] if the file does not exist,
    /// [`LoadError::Io`] if it cannot be read, [`LoadError::Truncated`] if it
    /// ends early, [`LoadError::Corrupt`] if it is not a valid snapshot, and
    /// [`LoadError::UnsupportedVersion`] if it was written by a newer format
    /// version.
    pub fn load(path: impl AsRef<Path>, clock: C) -> Result<Self, LoadError> {
        let records = persist::decode(&fs::read(path)?)?;
        let now_millis = clock.now_millis();
        let mut entries = HashMap::with_capacity(records.len());
        for record in records {
            // A remaining time past the end of the clock's range is treated as
            // never expiring, matching `set_with_ttl`.
            let expires_at_millis = record
                .remaining_millis
                .and_then(|remaining| now_millis.checked_add(remaining));
            match entries.entry(record.key) {
                hash_map::Entry::Occupied(_) => {
                    return Err(LoadError::Corrupt("duplicate key"));
                }
                hash_map::Entry::Vacant(slot) => {
                    slot.insert(Entry {
                        value: record.value,
                        expires_at_millis,
                    });
                }
            }
        }
        Ok(Self { clock, entries })
    }

    /// Applies every change in `batch`, in order, or none of them.
    ///
    /// All changes see the same instant, so no key expires partway through
    /// the batch. A put behaves like [`set`](Self::set). A remove requires
    /// the key to have a live value at that point in the batch, taking
    /// earlier changes in the batch into account; removing a key put earlier
    /// in the batch succeeds, and removing a key twice fails.
    ///
    /// # Errors
    ///
    /// Returns [`ApplyError::KeyNotFound`] naming the first remove whose key
    /// has no live value. The store is left unchanged.
    pub fn apply(&mut self, batch: Batch) -> Result<(), ApplyError> {
        self.check_batch(&batch)?;
        for op in batch.ops {
            match op {
                Op::Put { key, value } => self.insert(key, value, None),
                Op::Remove { key } => {
                    self.entries.remove(&key);
                }
            }
        }
        Ok(())
    }

    /// Checks that every change in `batch` would succeed, without changing
    /// the store.
    fn check_batch(&self, batch: &Batch) -> Result<(), ApplyError> {
        let now_millis = self.clock.now_millis();
        // Liveness of keys changed by the batch so far, which overrides the
        // store's state for those keys.
        let mut live_in_batch: HashMap<&str, bool> = HashMap::new();
        for (index, op) in batch.ops.iter().enumerate() {
            match op {
                Op::Put { key, .. } => {
                    live_in_batch.insert(key, true);
                }
                Op::Remove { key } => {
                    let live = live_in_batch.get(key.as_str()).copied().unwrap_or_else(|| {
                        self.entries
                            .get(key)
                            .is_some_and(|entry| entry.is_live(now_millis))
                    });
                    if !live {
                        return Err(ApplyError::KeyNotFound {
                            key: key.clone(),
                            index,
                        });
                    }
                    live_in_batch.insert(key, false);
                }
            }
        }
        Ok(())
    }

    fn insert(&mut self, key: String, value: Vec<u8>, expires_at_millis: Option<u64>) {
        self.entries.insert(
            key,
            Entry {
                value,
                expires_at_millis,
            },
        );
    }
}

/// Converts `ttl` to whole milliseconds, rounding up. Returns `None` if the
/// result does not fit in a `u64`.
fn ttl_to_millis(ttl: Duration) -> Option<u64> {
    let millis = ttl.as_nanos().div_ceil(1_000_000);
    u64::try_from(millis).ok()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::clock::{ManualClock, SystemClock};

    /// A uniquely named directory that is removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "kvlite-test-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn new_store() -> (Store<ManualClock>, ManualClock) {
        let clock = ManualClock::new();
        (Store::new(clock.clone()), clock)
    }

    #[test]
    fn get_missing_key_returns_none() {
        let (store, _) = new_store();
        assert_eq!(store.get("missing"), None);
    }

    #[test]
    fn set_then_get_returns_value() {
        let (mut store, _) = new_store();
        store.set("k", b"v".to_vec());
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn set_accepts_owned_and_borrowed_keys() {
        let (mut store, _) = new_store();
        store.set(String::from("owned"), vec![1]);
        store.set("borrowed", vec![2]);
        assert_eq!(store.get("owned"), Some(vec![1]));
        assert_eq!(store.get("borrowed"), Some(vec![2]));
    }

    #[test]
    fn empty_key_and_empty_value_are_stored() {
        let (mut store, _) = new_store();
        store.set("", Vec::new());
        assert_eq!(store.get(""), Some(Vec::new()));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn set_without_ttl_never_expires() {
        let (mut store, clock) = new_store();
        store.set("k", b"v".to_vec());
        clock.advance_millis(u64::MAX);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn set_replaces_value() {
        let (mut store, _) = new_store();
        store.set("k", b"old".to_vec());
        store.set("k", b"new".to_vec());
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn value_is_live_until_ttl_elapses() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(100));
        clock.advance_millis(99);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
        clock.advance_millis(1);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn ttl_is_measured_from_time_of_set() {
        let (mut store, clock) = new_store();
        clock.advance_millis(1_000);
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(100));
        clock.advance_millis(99);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
        clock.advance_millis(1);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn zero_ttl_is_immediately_expired() {
        let (mut store, _) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::ZERO);
        assert_eq!(store.get("k"), None);
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn sub_millisecond_ttl_rounds_up() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_micros(1_500));
        clock.advance_millis(1);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
        clock.advance_millis(1);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn huge_ttl_never_expires() {
        let (mut store, clock) = new_store();
        clock.advance_millis(10);
        store.set_with_ttl("max", b"v".to_vec(), Duration::MAX);
        store.set_with_ttl("overflow", b"v".to_vec(), Duration::from_millis(u64::MAX));
        clock.advance_millis(u64::MAX - 10);
        assert_eq!(store.get("max"), Some(b"v".to_vec()));
        assert_eq!(store.get("overflow"), Some(b"v".to_vec()));
    }

    #[test]
    fn set_with_ttl_replaces_unlimited_entry() {
        let (mut store, clock) = new_store();
        store.set("k", b"old".to_vec());
        store.set_with_ttl("k", b"new".to_vec(), Duration::from_millis(10));
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
        clock.advance_millis(10);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn set_clears_previous_ttl() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        store.set("k", b"new".to_vec());
        clock.advance_millis(1_000);
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn set_with_ttl_resets_expiry() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"v1".to_vec(), Duration::from_millis(10));
        clock.advance_millis(5);
        store.set_with_ttl("k", b"v2".to_vec(), Duration::from_millis(10));
        clock.advance_millis(9);
        assert_eq!(store.get("k"), Some(b"v2".to_vec()));
        clock.advance_millis(1);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn set_with_shorter_ttl_shortens_expiry() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"v1".to_vec(), Duration::from_millis(100));
        store.set_with_ttl("k", b"v2".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn expired_key_can_be_set_again() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        store.set("k", b"new".to_vec());
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn delete_live_key_returns_true_and_removes_it() {
        let (mut store, _) = new_store();
        store.set("k", b"v".to_vec());
        assert!(store.delete("k"));
        assert_eq!(store.get("k"), None);
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn delete_missing_key_returns_false() {
        let (mut store, _) = new_store();
        assert!(!store.delete("missing"));
    }

    #[test]
    fn delete_twice_returns_false_second_time() {
        let (mut store, _) = new_store();
        store.set("k", b"v".to_vec());
        assert!(store.delete("k"));
        assert!(!store.delete("k"));
    }

    #[test]
    fn delete_expired_key_returns_false() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        assert!(!store.delete("k"));
    }

    #[test]
    fn delete_unexpired_ttl_key_returns_true() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        clock.advance_millis(9);
        assert!(store.delete("k"));
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn len_counts_only_live_keys() {
        let (mut store, clock) = new_store();
        assert_eq!(store.len(), 0);
        assert!(store.is_empty());
        store.set("forever", b"v".to_vec());
        store.set_with_ttl("short", b"v".to_vec(), Duration::from_millis(10));
        store.set_with_ttl("long", b"v".to_vec(), Duration::from_millis(20));
        assert_eq!(store.len(), 3);
        clock.advance_millis(10);
        assert_eq!(store.len(), 2);
        clock.advance_millis(10);
        assert_eq!(store.len(), 1);
        assert!(!store.is_empty());
        assert!(store.delete("forever"));
        assert_eq!(store.len(), 0);
        assert!(store.is_empty());
    }

    #[test]
    fn works_with_system_clock() {
        let mut store = Store::new(SystemClock);
        store.set("k", b"v".to_vec());
        store.set_with_ttl("t", b"v".to_vec(), Duration::from_secs(3_600));
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
        assert_eq!(store.get("t"), Some(b"v".to_vec()));
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn store_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Store<SystemClock>>();
        assert_send_sync::<Store<ManualClock>>();
    }

    #[test]
    fn save_and_load_round_trips_arbitrary_keys_and_values() {
        let dir = TempDir::new();
        let path = dir.path("snapshot");
        let all_bytes: Vec<u8> = (0..=255).collect();
        let keys = [
            "",
            "plain",
            "with space",
            "new\nline",
            "nul\0byte",
            "ünïcödé 😀",
            "\r\n",
        ];
        let (mut store, _) = new_store();
        for (i, key) in keys.iter().enumerate() {
            store.set(*key, all_bytes[i..].to_vec());
        }
        store.set("empty", Vec::new());
        store.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.len(), keys.len() + 1);
        for (i, key) in keys.iter().enumerate() {
            assert_eq!(
                loaded.get(key),
                Some(all_bytes[i..].to_vec()),
                "key {key:?}"
            );
        }
        assert_eq!(loaded.get("empty"), Some(Vec::new()));
    }

    #[test]
    fn empty_store_round_trips() {
        let dir = TempDir::new();
        let path = dir.path("snapshot");
        let (store, _) = new_store();
        store.save(&path).unwrap();
        assert!(Store::load(&path, ManualClock::new()).unwrap().is_empty());
    }

    #[test]
    fn remaining_ttl_counts_from_load() {
        let dir = TempDir::new();
        let path = dir.path("snapshot");
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_secs(15));
        clock.advance_millis(5_000);
        store.save(&path).unwrap();

        // The loading clock is unrelated to the saving clock.
        let load_clock = ManualClock::new();
        load_clock.advance_millis(1_000_000);
        let loaded = Store::load(&path, load_clock.clone()).unwrap();
        load_clock.advance_millis(9_999);
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
        load_clock.advance_millis(1);
        assert_eq!(loaded.get("k"), None);
    }

    #[test]
    fn keys_without_ttl_never_expire_after_load() {
        let dir = TempDir::new();
        let path = dir.path("snapshot");
        let (mut store, _) = new_store();
        store.set("k", b"v".to_vec());
        store.save(&path).unwrap();

        let clock = ManualClock::new();
        let loaded = Store::load(&path, clock.clone()).unwrap();
        clock.advance_millis(u64::MAX);
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn remaining_ttl_past_end_of_clock_never_expires() {
        let dir = TempDir::new();
        let path = dir.path("snapshot");
        let (mut store, _) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(u64::MAX - 1));
        store.save(&path).unwrap();

        let clock = ManualClock::new();
        clock.advance_millis(10);
        let loaded = Store::load(&path, clock.clone()).unwrap();
        clock.advance_millis(u64::MAX - 10);
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn expired_keys_are_not_saved() {
        let dir = TempDir::new();
        let path = dir.path("snapshot");
        let (mut store, clock) = new_store();
        store.set("live", b"v".to_vec());
        store.set_with_ttl("expired", b"v".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        store.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.len(), 1);
        // Not merely hidden: the expired entry is absent from the file.
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.get("expired"), None);
    }

    #[test]
    fn save_replaces_existing_file_and_leaves_no_temp_files() {
        let dir = TempDir::new();
        let path = dir.path("snapshot");
        fs::write(&path, b"old contents").unwrap();
        let (mut store, _) = new_store();
        store.set("k", b"v".to_vec());
        store.save(&path).unwrap();
        store.set("k", b"v2".to_vec());
        store.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.get("k"), Some(b"v2".to_vec()));
        let names: Vec<_> = fs::read_dir(&dir.0)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec!["snapshot"]);
    }

    #[test]
    fn save_into_missing_directory_fails() {
        let dir = TempDir::new();
        let (store, _) = new_store();
        let err = store.save(dir.path("missing/snapshot")).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn save_to_path_without_file_name_fails() {
        let (store, _) = new_store();
        let err = store.save("..").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn load_missing_file_is_not_found() {
        let dir = TempDir::new();
        let result = Store::load(dir.path("missing"), ManualClock::new());
        assert!(matches!(result, Err(LoadError::NotFound)), "{result:?}");
    }

    #[test]
    fn load_directory_is_io_error() {
        let dir = TempDir::new();
        let result = Store::load(&dir.0, ManualClock::new());
        assert!(matches!(result, Err(LoadError::Io(_))), "{result:?}");
    }

    #[test]
    fn load_truncated_file_is_truncated() {
        let dir = TempDir::new();
        let path = dir.path("snapshot");
        let (mut store, _) = new_store();
        store.set("k", b"value".to_vec());
        store.save(&path).unwrap();
        let bytes = fs::read(&path).unwrap();
        fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();

        let result = Store::load(&path, ManualClock::new());
        assert!(matches!(result, Err(LoadError::Truncated)), "{result:?}");
    }

    #[test]
    fn load_corrupted_file_is_corrupt() {
        let dir = TempDir::new();
        let path = dir.path("snapshot");
        let (mut store, _) = new_store();
        store.set("k", b"value".to_vec());
        store.save(&path).unwrap();
        let mut bytes = fs::read(&path).unwrap();
        *bytes.last_mut().unwrap() ^= 0xff;
        fs::write(&path, &bytes).unwrap();

        let result = Store::load(&path, ManualClock::new());
        assert!(matches!(result, Err(LoadError::Corrupt(_))), "{result:?}");
    }

    #[test]
    fn load_duplicate_keys_is_corrupt() {
        let dir = TempDir::new();
        let path = dir.path("snapshot");
        let record = Record {
            key: "k",
            value: &b"v"[..],
            remaining_millis: None,
        };
        fs::write(&path, persist::encode(&[record.clone(), record])).unwrap();

        let result = Store::load(&path, ManualClock::new());
        assert!(matches!(result, Err(LoadError::Corrupt(_))), "{result:?}");
    }

    #[test]
    fn load_error_messages_are_descriptive() {
        assert_eq!(LoadError::NotFound.to_string(), "snapshot file not found");
        assert_eq!(
            LoadError::Truncated.to_string(),
            "snapshot file is truncated"
        );
        assert_eq!(
            LoadError::Corrupt("bad").to_string(),
            "snapshot file is corrupt: bad"
        );
        assert_eq!(
            LoadError::UnsupportedVersion(7).to_string(),
            "unsupported snapshot format version 7"
        );
    }

    fn batch(ops: &[(&str, Option<&[u8]>)]) -> Batch {
        let mut batch = Batch::new();
        for (key, value) in ops {
            match value {
                Some(value) => batch.put(*key, value.to_vec()),
                None => batch.remove(*key),
            }
        }
        batch
    }

    /// Returns every live key and value, sorted by key.
    fn contents<C: Clock>(store: &Store<C>) -> Vec<(String, Vec<u8>)> {
        let mut contents: Vec<_> = store
            .entries
            .keys()
            .filter_map(|key| store.get(key).map(|value| (key.clone(), value)))
            .collect();
        contents.sort();
        contents
    }

    #[test]
    fn apply_empty_batch_changes_nothing() {
        let (mut store, _) = new_store();
        store.set("k", b"v".to_vec());
        store.apply(Batch::new()).unwrap();
        assert_eq!(contents(&store), vec![("k".to_string(), b"v".to_vec())]);
    }

    #[test]
    fn apply_puts_and_removes() {
        let (mut store, _) = new_store();
        store.set("old", b"1".to_vec());
        store.set("kept", b"2".to_vec());
        store
            .apply(batch(&[
                ("new", Some(b"3")),
                ("old", None),
                ("kept", Some(b"4")),
            ]))
            .unwrap();
        assert_eq!(
            contents(&store),
            vec![
                ("kept".to_string(), b"4".to_vec()),
                ("new".to_string(), b"3".to_vec())
            ]
        );
    }

    #[test]
    fn apply_put_clears_existing_ttl() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        store.apply(batch(&[("k", Some(b"new"))])).unwrap();
        clock.advance_millis(1_000);
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn apply_later_put_wins() {
        let (mut store, _) = new_store();
        store
            .apply(batch(&[("k", Some(b"1")), ("k", Some(b"2"))]))
            .unwrap();
        assert_eq!(store.get("k"), Some(b"2".to_vec()));
    }

    #[test]
    fn apply_can_remove_key_put_earlier_in_batch() {
        let (mut store, _) = new_store();
        store
            .apply(batch(&[("k", Some(b"v")), ("k", None)]))
            .unwrap();
        assert_eq!(store.get("k"), None);
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn apply_can_put_key_removed_earlier_in_batch() {
        let (mut store, _) = new_store();
        store.set("k", b"old".to_vec());
        store
            .apply(batch(&[("k", None), ("k", Some(b"new"))]))
            .unwrap();
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn apply_can_remove_expired_key_after_putting_it() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        store
            .apply(batch(&[("k", Some(b"new")), ("k", None)]))
            .unwrap();
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn apply_remove_missing_key_fails_and_changes_nothing() {
        let (mut store, _) = new_store();
        store.set("a", b"1".to_vec());
        store.set("b", b"2".to_vec());
        let before = contents(&store);

        let result = store.apply(batch(&[
            ("a", None),
            ("b", Some(b"changed")),
            ("c", Some(b"3")),
            ("missing", None),
            ("b", None),
        ]));
        assert_eq!(
            result,
            Err(ApplyError::KeyNotFound {
                key: "missing".to_string(),
                index: 3
            })
        );
        assert_eq!(contents(&store), before);
    }

    #[test]
    fn apply_remove_expired_key_fails() {
        let (mut store, clock) = new_store();
        store.set("live", b"v".to_vec());
        store.set_with_ttl("expired", b"v".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);

        let result = store.apply(batch(&[("live", None), ("expired", None)]));
        assert_eq!(
            result,
            Err(ApplyError::KeyNotFound {
                key: "expired".to_string(),
                index: 1
            })
        );
        assert_eq!(store.get("live"), Some(b"v".to_vec()));
    }

    #[test]
    fn apply_remove_same_key_twice_fails() {
        let (mut store, _) = new_store();
        store.set("k", b"v".to_vec());
        let result = store.apply(batch(&[("k", None), ("k", None)]));
        assert_eq!(
            result,
            Err(ApplyError::KeyNotFound {
                key: "k".to_string(),
                index: 1
            })
        );
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn apply_reports_first_failing_remove() {
        let (mut store, _) = new_store();
        let result = store.apply(batch(&[("x", None), ("y", None)]));
        assert_eq!(
            result,
            Err(ApplyError::KeyNotFound {
                key: "x".to_string(),
                index: 0
            })
        );
    }

    #[test]
    fn failed_apply_preserves_ttls() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        let result = store.apply(batch(&[("k", Some(b"forever")), ("missing", None)]));
        assert!(result.is_err());
        clock.advance_millis(9);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
        clock.advance_millis(1);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn store_is_usable_after_failed_apply() {
        let (mut store, _) = new_store();
        assert!(store.apply(batch(&[("missing", None)])).is_err());
        store.apply(batch(&[("k", Some(b"v"))])).unwrap();
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn batch_keys_accept_arbitrary_characters() {
        let (mut store, _) = new_store();
        store
            .apply(batch(&[("", Some(b"")), ("ünï\0😀", Some(b"\xff"))]))
            .unwrap();
        store.apply(batch(&[("", None)])).unwrap();
        assert_eq!(
            contents(&store),
            vec![("ünï\0😀".to_string(), b"\xff".to_vec())]
        );
    }
}
