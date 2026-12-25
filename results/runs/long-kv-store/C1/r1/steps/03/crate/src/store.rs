//! In-memory key-value storage with optional per-key expiry.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::batch::{ApplyError, Batch, Op};
use crate::clock::Clock;
use crate::persist::{self, LoadError};

/// A stored value together with the time at which it stops being live.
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
/// Time is read from the [`Clock`] supplied to [`Store::new`], so tests can
/// control expiry with [`ManualClock`](crate::clock::ManualClock).
///
/// Expired entries are invisible to every read operation. They keep using
/// memory until they are overwritten, deleted, or removed by
/// [`Store::purge_expired`].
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

    /// Stores `value` under `key` with no expiry.
    ///
    /// Replaces any existing value for `key`, including its expiry.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.insert(key.into(), value.into(), None);
    }

    /// Stores `value` under `key` so that it expires `ttl` from now.
    ///
    /// Replaces any existing value for `key`, including its expiry. The clock
    /// has millisecond resolution, so `ttl` is rounded up to a whole number of
    /// milliseconds; a value is never treated as expired before `ttl` has
    /// elapsed. A zero `ttl` stores a value that is already expired.
    pub fn set_with_ttl(
        &mut self,
        key: impl Into<String>,
        value: impl Into<Vec<u8>>,
        ttl: Duration,
    ) {
        let expires_at_millis = self.clock.now_millis().saturating_add(ceil_millis(ttl));
        self.insert(key.into(), value.into(), Some(expires_at_millis));
    }

    /// Returns a copy of the value stored under `key`, or `None` if there is
    /// no value or it has expired.
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let now_millis = self.clock.now_millis();
        self.entries
            .get(key)
            .filter(|entry| entry.is_live(now_millis))
            .map(|entry| entry.value.clone())
    }

    /// Removes the value stored under `key`.
    ///
    /// Returns `true` if a live value was removed, and `false` if there was no
    /// value or it had already expired.
    pub fn delete(&mut self, key: &str) -> bool {
        let now_millis = self.clock.now_millis();
        self.entries
            .remove(key)
            .is_some_and(|entry| entry.is_live(now_millis))
    }

    /// Returns the number of live (unexpired) keys.
    ///
    /// This takes time proportional to the number of stored entries, including
    /// expired ones that have not been purged.
    pub fn len(&self) -> usize {
        let now_millis = self.clock.now_millis();
        self.entries
            .values()
            .filter(|entry| entry.is_live(now_millis))
            .count()
    }

    /// Returns `true` if the store has no live keys.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Frees the memory held by expired entries.
    ///
    /// This does not change what any other method returns.
    pub fn purge_expired(&mut self) {
        let now_millis = self.clock.now_millis();
        self.entries.retain(|_, entry| entry.is_live(now_millis));
    }

    /// Writes every live key, its value, and its remaining time-to-live to
    /// the file at `path`, replacing the file if it exists.
    ///
    /// The file is replaced atomically: it is written to a temporary file in
    /// the same directory, flushed to disk, and then renamed over `path`. If
    /// this fails, `path` keeps its previous contents, though a temporary file
    /// may be left behind.
    ///
    /// # Errors
    ///
    /// Returns any I/O error from creating, writing, syncing, or renaming the
    /// file.
    pub fn save(&self, path: impl AsRef<Path>) -> io::Result<()> {
        let now_millis = self.clock.now_millis();
        let live: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.is_live(now_millis))
            .map(|(key, entry)| {
                let remaining_millis = entry
                    .expires_at_millis
                    .map(|expires_at| expires_at - now_millis);
                (key.as_str(), entry.value.as_slice(), remaining_millis)
            })
            .collect();
        write_atomically(path.as_ref(), &persist::encode(live.into_iter()))
    }

    /// Creates a store from a file written by [`Store::save`], reading the
    /// current time from `clock`.
    ///
    /// Each key's remaining time-to-live restarts from the moment of loading:
    /// a key saved with 10 seconds left expires 10 seconds after this call.
    ///
    /// # Errors
    ///
    /// Returns a [`LoadError`] that distinguishes a missing file, other I/O
    /// errors, a truncated file, a file from an unsupported format version,
    /// and a corrupt file.
    pub fn load(path: impl AsRef<Path>, clock: C) -> Result<Self, LoadError> {
        let records = persist::decode(&fs::read(path)?)?;
        let mut store = Self::new(clock);
        let now_millis = store.clock.now_millis();
        for (key, value, remaining_millis) in records {
            let expires_at_millis =
                remaining_millis.map(|remaining| now_millis.saturating_add(remaining));
            store.insert(key, value, expires_at_millis);
        }
        Ok(store)
    }

    /// Applies every change in `batch` in order, or none of them.
    ///
    /// Each change sees the effects of the ones before it, so a batch may put
    /// a key and then remove it. All changes are judged at a single instant,
    /// so no value can expire partway through the batch.
    ///
    /// # Errors
    ///
    /// Returns [`ApplyError::MissingKey`] for the first removal of a key with
    /// no live value at that point in the batch. The store is left unchanged.
    pub fn apply(&mut self, batch: Batch) -> Result<(), ApplyError> {
        let now_millis = self.clock.now_millis();

        // Check the whole batch before changing anything, tracking how earlier
        // changes in the batch affect whether each key is live.
        let mut pending_liveness: HashMap<&str, bool> = HashMap::new();
        for (index, op) in batch.ops().iter().enumerate() {
            match op {
                Op::Put { key, .. } => {
                    pending_liveness.insert(key, true);
                }
                Op::Remove { key } => {
                    let is_live =
                        pending_liveness
                            .get(key.as_str())
                            .copied()
                            .unwrap_or_else(|| {
                                self.entries
                                    .get(key)
                                    .is_some_and(|entry| entry.is_live(now_millis))
                            });
                    if !is_live {
                        return Err(ApplyError::MissingKey {
                            key: key.clone(),
                            index,
                        });
                    }
                    pending_liveness.insert(key, false);
                }
            }
        }

        // Every change is now known to succeed.
        for op in batch.into_ops() {
            match op {
                Op::Put { key, value } => self.insert(key, value, None),
                Op::Remove { key } => {
                    self.entries.remove(&key);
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

/// Converts `duration` to whole milliseconds, rounding up and saturating at
/// `u64::MAX`.
fn ceil_millis(duration: Duration) -> u64 {
    let millis = duration.as_nanos().div_ceil(1_000_000);
    u64::try_from(millis).unwrap_or(u64::MAX)
}

/// Replaces the file at `path` with `contents` so that a crash or error never
/// leaves a partially written file at `path`.
fn write_atomically(path: &Path, contents: &[u8]) -> io::Result<()> {
    // Distinguish temporary files from concurrent saves in this process and
    // in other processes.
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let mut temp_name = OsString::from(".");
    temp_name.push(file_name);
    temp_name.push(format!(".{}.{id}.tmp", process::id()));
    let temp_path = path.with_file_name(temp_name);

    let result = (|| {
        let mut file = File::create(&temp_path)?;
        file.write_all(contents)?;
        file.sync_all()?;
        fs::rename(&temp_path, path)?;
        sync_parent_dir(path)
    })();
    if result.is_err() {
        // Best effort: the original error is more useful than a cleanup error.
        let _ = fs::remove_file(&temp_path);
    }
    result
}

/// Makes a completed rename in `path`'s directory durable.
#[cfg(unix)]
fn sync_parent_dir(path: &Path) -> io::Result<()> {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    File::open(parent)?.sync_all()
}

/// Directories cannot be synced this way on non-Unix platforms.
#[cfg(not(unix))]
fn sync_parent_dir(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{ManualClock, SystemClock};
    use crate::persist::Corruption;
    use std::path::PathBuf;

    fn new_store() -> (Store<ManualClock>, ManualClock) {
        let clock = ManualClock::new();
        (Store::new(clock.clone()), clock)
    }

    #[test]
    fn get_returns_none_for_missing_key() {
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
    fn set_accepts_borrowed_key_and_value() {
        let (mut store, _) = new_store();
        let key = String::from("k");
        store.set(key.as_str(), &b"v"[..]);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn empty_key_and_value_are_stored() {
        let (mut store, _) = new_store();
        store.set("", Vec::new());
        assert_eq!(store.get(""), Some(Vec::new()));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn set_without_ttl_never_expires() {
        let (mut store, clock) = new_store();
        store.set("k", b"v".to_vec());
        clock.advance_millis(u64::MAX / 2);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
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
    fn ttl_is_measured_from_when_value_was_set() {
        let (mut store, clock) = new_store();
        clock.advance_millis(1_000);
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(100));
        clock.advance_millis(99);
        assert!(store.get("k").is_some());
        clock.advance_millis(1);
        assert!(store.get("k").is_none());
    }

    #[test]
    fn zero_ttl_is_expired_immediately() {
        let (mut store, _) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::ZERO);
        assert_eq!(store.get("k"), None);
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn sub_millisecond_ttl_rounds_up() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_micros(1));
        assert!(store.get("k").is_some());
        clock.advance_millis(1);
        assert!(store.get("k").is_none());
    }

    #[test]
    fn huge_ttl_does_not_overflow() {
        let (mut store, clock) = new_store();
        clock.advance_millis(1_000);
        store.set_with_ttl("k", b"v".to_vec(), Duration::MAX);
        clock.advance_millis(u64::MAX / 2);
        assert!(store.get("k").is_some());
    }

    #[test]
    fn set_replaces_value_and_clears_ttl() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        store.set("k", b"new".to_vec());
        clock.advance_millis(1_000);
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn set_with_ttl_replaces_value_and_adds_ttl() {
        let (mut store, clock) = new_store();
        store.set("k", b"old".to_vec());
        store.set_with_ttl("k", b"new".to_vec(), Duration::from_millis(10));
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
        clock.advance_millis(10);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn set_with_ttl_replaces_previous_ttl() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"v1".to_vec(), Duration::from_millis(10));
        clock.advance_millis(5);
        store.set_with_ttl("k", b"v2".to_vec(), Duration::from_millis(100));
        clock.advance_millis(50);
        assert_eq!(store.get("k"), Some(b"v2".to_vec()));
        clock.advance_millis(50);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn set_revives_expired_key() {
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
        assert!(!store.delete("k"));
    }

    #[test]
    fn delete_missing_key_returns_false() {
        let (mut store, _) = new_store();
        assert!(!store.delete("missing"));
    }

    #[test]
    fn delete_expired_key_returns_false() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        assert!(!store.delete("k"));
    }

    #[test]
    fn len_counts_only_live_keys() {
        let (mut store, clock) = new_store();
        assert_eq!(store.len(), 0);
        assert!(store.is_empty());

        store.set("forever", b"v".to_vec());
        store.set_with_ttl("short", b"v".to_vec(), Duration::from_millis(10));
        store.set_with_ttl("long", b"v".to_vec(), Duration::from_millis(100));
        assert_eq!(store.len(), 3);

        clock.advance_millis(10);
        assert_eq!(store.len(), 2);

        clock.advance_millis(90);
        assert_eq!(store.len(), 1);
        assert!(!store.is_empty());
    }

    #[test]
    fn len_does_not_double_count_overwritten_key() {
        let (mut store, _) = new_store();
        store.set("k", b"v1".to_vec());
        store.set("k", b"v2".to_vec());
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn len_reflects_delete() {
        let (mut store, _) = new_store();
        store.set("a", b"v".to_vec());
        store.set("b", b"v".to_vec());
        store.delete("a");
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn purge_expired_removes_only_expired_entries() {
        let (mut store, clock) = new_store();
        store.set("forever", b"v".to_vec());
        store.set_with_ttl("short", b"v".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);

        store.purge_expired();

        assert_eq!(store.entries.len(), 1);
        assert_eq!(store.get("forever"), Some(b"v".to_vec()));
        assert_eq!(store.len(), 1);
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

    /// A uniquely named directory that is deleted when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT_ID: AtomicU64 = AtomicU64::new(0);
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("kvlite-test-{}-{id}", process::id()));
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

    fn file_names(dir: &TempDir) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&dir.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn save_and_load_round_trips_values() {
        let dir = TempDir::new();
        let path = dir.join("snapshot");
        let (mut store, _) = new_store();
        store.set("plain", b"value".to_vec());
        store.set_with_ttl("ttl", b"expiring".to_vec(), Duration::from_secs(60));
        store.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();

        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded.get("plain"), Some(b"value".to_vec()));
        assert_eq!(loaded.get("ttl"), Some(b"expiring".to_vec()));
    }

    #[test]
    fn save_and_load_handles_any_bytes_and_characters() {
        let dir = TempDir::new();
        let path = dir.join("snapshot");
        let all_bytes: Vec<u8> = (0..=255).collect();
        let keys = [
            "",
            "with space",
            "new\nline",
            "tab\tand\0nul",
            "日本語",
            "🦀",
            "KVLT",
        ];
        let (mut store, _) = new_store();
        for key in keys {
            store.set(key, all_bytes.clone());
        }
        store.set("empty value", Vec::new());
        store.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();

        assert_eq!(loaded.len(), keys.len() + 1);
        for key in keys {
            assert_eq!(loaded.get(key).as_ref(), Some(&all_bytes), "key {key:?}");
        }
        assert_eq!(loaded.get("empty value"), Some(Vec::new()));
    }

    #[test]
    fn save_and_load_empty_store() {
        let dir = TempDir::new();
        let path = dir.join("snapshot");
        let (store, _) = new_store();
        store.save(&path).unwrap();
        assert!(Store::load(&path, ManualClock::new()).unwrap().is_empty());
    }

    #[test]
    fn loaded_ttl_counts_from_load_time() {
        let dir = TempDir::new();
        let path = dir.join("snapshot");
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_secs(14));
        clock.advance_millis(4_000);
        store.save(&path).unwrap();

        // The new clock is unrelated to the old one; only the remaining
        // 10 seconds should carry over.
        let new_clock = ManualClock::new();
        new_clock.advance_millis(1_000_000);
        let loaded = Store::load(&path, new_clock.clone()).unwrap();
        new_clock.advance_millis(9_999);
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
        new_clock.advance_millis(1);
        assert_eq!(loaded.get("k"), None);
    }

    #[test]
    fn loaded_value_without_ttl_never_expires() {
        let dir = TempDir::new();
        let path = dir.join("snapshot");
        let (mut store, _) = new_store();
        store.set("k", b"v".to_vec());
        store.save(&path).unwrap();

        let clock = ManualClock::new();
        let loaded = Store::load(&path, clock.clone()).unwrap();
        clock.advance_millis(u64::MAX / 2);
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn save_omits_expired_keys() {
        let dir = TempDir::new();
        let path = dir.join("snapshot");
        let (mut store, clock) = new_store();
        store.set("live", b"v".to_vec());
        store.set_with_ttl("expired", b"v".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        store.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.get("expired"), None);
    }

    #[test]
    fn save_replaces_existing_file_and_leaves_no_temp_files() {
        let dir = TempDir::new();
        let path = dir.join("snapshot");
        let (mut store, _) = new_store();
        store.set("old", b"v".to_vec());
        store.save(&path).unwrap();
        store.delete("old");
        store.set("new", b"v".to_vec());
        store.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.get("old"), None);
        assert_eq!(loaded.get("new"), Some(b"v".to_vec()));
        assert_eq!(file_names(&dir), ["snapshot"]);
    }

    #[test]
    fn failed_save_keeps_previous_file() {
        let dir = TempDir::new();
        let path = dir.join("snapshot");
        let (mut store, _) = new_store();
        store.set("k", b"v".to_vec());
        store.save(&path).unwrap();

        // Renaming a file over a non-empty directory fails.
        let blocked = dir.join("blocked");
        fs::create_dir(&blocked).unwrap();
        fs::write(blocked.join("child"), b"").unwrap();
        assert!(store.save(&blocked).is_err());

        assert!(Store::load(&path, ManualClock::new()).is_ok());
        assert_eq!(file_names(&dir), ["blocked", "snapshot"]);
    }

    #[test]
    fn save_into_missing_directory_is_io_error() {
        let dir = TempDir::new();
        let (store, _) = new_store();
        let err = store
            .save(dir.join("no-such-dir").join("snapshot"))
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn load_missing_file_is_not_found() {
        let dir = TempDir::new();
        let result = Store::load(dir.join("missing"), ManualClock::new());
        assert!(matches!(result, Err(LoadError::NotFound)));
    }

    #[test]
    fn load_unreadable_path_is_io_error() {
        let dir = TempDir::new();
        // Reading a directory as a file fails with an error other than
        // "not found".
        let result = Store::load(&dir.0, ManualClock::new());
        assert!(matches!(result, Err(LoadError::Io(_))), "{result:?}");
    }

    #[test]
    fn load_truncated_file_is_truncated() {
        let dir = TempDir::new();
        let path = dir.join("snapshot");
        let (mut store, _) = new_store();
        store.set("k", b"value".to_vec());
        store.save(&path).unwrap();
        let contents = fs::read(&path).unwrap();
        fs::write(&path, &contents[..contents.len() - 1]).unwrap();

        let result = Store::load(&path, ManualClock::new());
        assert!(matches!(result, Err(LoadError::Truncated)), "{result:?}");
    }

    #[test]
    fn load_damaged_file_is_corrupt() {
        let dir = TempDir::new();
        let path = dir.join("snapshot");
        let (mut store, _) = new_store();
        store.set("k", b"value".to_vec());
        store.save(&path).unwrap();
        let mut contents = fs::read(&path).unwrap();
        let last_value_byte = contents.len() - 6;
        contents[last_value_byte] ^= 0x20;
        fs::write(&path, &contents).unwrap();

        let result = Store::load(&path, ManualClock::new());
        assert!(
            matches!(
                result,
                Err(LoadError::Corrupt(Corruption::ChecksumMismatch))
            ),
            "{result:?}"
        );
    }

    #[test]
    fn load_foreign_file_is_corrupt() {
        let dir = TempDir::new();
        let path = dir.join("snapshot");
        fs::write(&path, b"key=value\n").unwrap();
        let result = Store::load(&path, ManualClock::new());
        assert!(
            matches!(result, Err(LoadError::Corrupt(Corruption::BadMagic))),
            "{result:?}"
        );
    }

    /// Returns every stored entry, including expired ones, for comparing
    /// store states exactly.
    fn snapshot(store: &Store<ManualClock>) -> Vec<(String, Vec<u8>, Option<u64>)> {
        let mut entries: Vec<_> = store
            .entries
            .iter()
            .map(|(key, entry)| (key.clone(), entry.value.clone(), entry.expires_at_millis))
            .collect();
        entries.sort();
        entries
    }

    #[test]
    fn apply_empty_batch_succeeds() {
        let (mut store, _) = new_store();
        store.set("k", b"v".to_vec());
        assert_eq!(store.apply(Batch::new()), Ok(()));
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn apply_puts_and_removes() {
        let (mut store, _) = new_store();
        store.set("old", b"v".to_vec());
        let mut batch = Batch::new();
        batch.put("a", b"1".to_vec());
        batch.put("b", b"2".to_vec());
        batch.remove("old");

        assert_eq!(store.apply(batch), Ok(()));

        assert_eq!(store.get("a"), Some(b"1".to_vec()));
        assert_eq!(store.get("b"), Some(b"2".to_vec()));
        assert_eq!(store.get("old"), None);
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn apply_runs_changes_in_order() {
        let (mut store, _) = new_store();
        let mut batch = Batch::new();
        batch.put("k", b"first".to_vec());
        batch.put("k", b"second".to_vec());
        batch.put("gone", b"v".to_vec());
        batch.remove("gone");
        batch.put("back", b"v".to_vec());
        batch.remove("back");
        batch.put("back", b"again".to_vec());

        assert_eq!(store.apply(batch), Ok(()));

        assert_eq!(store.get("k"), Some(b"second".to_vec()));
        assert_eq!(store.get("gone"), None);
        assert_eq!(store.get("back"), Some(b"again".to_vec()));
    }

    #[test]
    fn apply_put_clears_existing_ttl() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        let mut batch = Batch::new();
        batch.put("k", b"new".to_vec());
        store.apply(batch).unwrap();
        clock.advance_millis(1_000);
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn apply_can_remove_key_with_unexpired_ttl() {
        let (mut store, _) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        let mut batch = Batch::new();
        batch.remove("k");
        assert_eq!(store.apply(batch), Ok(()));
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn apply_removing_missing_key_fails_and_changes_nothing() {
        let (mut store, _) = new_store();
        store.set("keep", b"v".to_vec());
        store.set_with_ttl("ttl", b"v".to_vec(), Duration::from_secs(60));
        let before = snapshot(&store);

        let mut batch = Batch::new();
        batch.put("keep", b"overwritten".to_vec());
        batch.put("new", b"v".to_vec());
        batch.remove("ttl");
        batch.remove("missing");
        batch.put("after", b"v".to_vec());

        assert_eq!(
            store.apply(batch),
            Err(ApplyError::MissingKey {
                key: "missing".to_owned(),
                index: 3
            })
        );
        assert_eq!(snapshot(&store), before);
    }

    #[test]
    fn apply_removing_expired_key_fails() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        let before = snapshot(&store);
        let mut batch = Batch::new();
        batch.remove("k");

        assert_eq!(
            store.apply(batch),
            Err(ApplyError::MissingKey {
                key: "k".to_owned(),
                index: 0
            })
        );
        assert_eq!(snapshot(&store), before);
    }

    #[test]
    fn apply_removing_key_twice_fails() {
        let (mut store, _) = new_store();
        store.set("k", b"v".to_vec());
        let before = snapshot(&store);
        let mut batch = Batch::new();
        batch.remove("k");
        batch.remove("k");

        assert_eq!(
            store.apply(batch),
            Err(ApplyError::MissingKey {
                key: "k".to_owned(),
                index: 1
            })
        );
        assert_eq!(snapshot(&store), before);
    }

    #[test]
    fn apply_reports_first_failing_removal() {
        let (mut store, _) = new_store();
        let mut batch = Batch::new();
        batch.remove("first");
        batch.remove("second");
        assert_eq!(
            store.apply(batch),
            Err(ApplyError::MissingKey {
                key: "first".to_owned(),
                index: 0
            })
        );
    }

    #[test]
    fn apply_can_remove_key_put_earlier_over_expired_value() {
        let (mut store, clock) = new_store();
        store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        let mut batch = Batch::new();
        batch.put("k", b"new".to_vec());
        batch.remove("k");
        assert_eq!(store.apply(batch), Ok(()));
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn failed_apply_leaves_store_usable() {
        let (mut store, _) = new_store();
        let mut bad = Batch::new();
        bad.put("k", b"v".to_vec());
        bad.remove("missing");
        assert!(store.apply(bad).is_err());

        let mut good = Batch::new();
        good.put("k", b"v".to_vec());
        assert_eq!(store.apply(good), Ok(()));
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn apply_error_message_names_key() {
        let err = ApplyError::MissingKey {
            key: "user:42".to_owned(),
            index: 2,
        };
        assert!(err.to_string().contains("\"user:42\""), "{err}");
    }

    #[test]
    fn batch_tracks_length() {
        let mut batch = Batch::new();
        assert!(batch.is_empty());
        batch.put("a", b"1".to_vec());
        batch.remove("a");
        assert_eq!(batch.len(), 2);
        assert!(!batch.is_empty());
    }
}
