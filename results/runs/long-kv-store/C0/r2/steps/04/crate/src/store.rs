//! The in-memory key-value store.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::batch::{Batch, BatchError, Op};
use crate::clock::Clock;
use crate::persist::{self, PersistError, Record};

#[derive(Debug, Clone)]
struct Entry {
    value: Vec<u8>,
    /// Absolute expiry time in clock milliseconds; `None` means never expires.
    expires_at: Option<u64>,
}

impl Entry {
    fn is_live(&self, now: u64) -> bool {
        self.expires_at.is_none_or(|at| now < at)
    }
}

/// An in-memory key-value store with optional per-key expiry.
///
/// Time comes from the [`Clock`] passed to [`Store::new`]. A key set with a
/// TTL is live while `now < set_time + ttl` and expired from then on.
///
/// Expired entries are invisible to every read but are only reclaimed from
/// memory when overwritten, deleted, or swept by [`Store::purge_expired`].
#[derive(Debug)]
pub struct Store<C: Clock> {
    clock: C,
    entries: HashMap<String, Entry>,
}

impl<C: Clock> Store<C> {
    /// Creates an empty store that reads time from `clock`.
    pub fn new(clock: C) -> Self {
        Self { clock, entries: HashMap::new() }
    }

    /// Stores `value` under `key` with no expiry, replacing any previous
    /// value and expiry.
    pub fn set(&mut self, key: impl Into<String>, value: Vec<u8>) {
        self.entries.insert(key.into(), Entry { value, expires_at: None });
    }

    /// Stores `value` under `key`, expiring `ttl` from now. Replaces any
    /// previous value and expiry.
    ///
    /// The clock has millisecond resolution, so `ttl` is rounded *up* to a
    /// whole millisecond: any non-zero TTL keeps the value live for at least
    /// one tick. A zero TTL stores a value that is already expired. TTLs too
    /// large to represent are treated as "practically never".
    pub fn set_with_ttl(&mut self, key: impl Into<String>, value: Vec<u8>, ttl: Duration) {
        let expires_at = self.clock.now_millis().saturating_add(ttl_millis(ttl));
        self.entries.insert(key.into(), Entry { value, expires_at: Some(expires_at) });
    }

    /// Returns a copy of the value for `key`, or `None` if it is missing or
    /// expired.
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let now = self.clock.now_millis();
        self.entries.get(key).filter(|e| e.is_live(now)).map(|e| e.value.clone())
    }

    /// Removes `key`. Returns `true` only if a live value was removed; an
    /// expired entry is dropped too but reports `false`.
    pub fn delete(&mut self, key: &str) -> bool {
        let now = self.clock.now_millis();
        self.entries.remove(key).is_some_and(|e| e.is_live(now))
    }

    /// Number of live (unexpired) keys. Runs in O(n).
    pub fn len(&self) -> usize {
        let now = self.clock.now_millis();
        self.entries.values().filter(|e| e.is_live(now)).count()
    }

    /// Whether the store has no live keys.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Frees memory held by expired entries. Returns how many were removed.
    pub fn purge_expired(&mut self) -> usize {
        let now = self.clock.now_millis();
        let before = self.entries.len();
        self.entries.retain(|_, e| e.is_live(now));
        before - self.entries.len()
    }

    /// Applies every change in `batch`, in order, or none of them.
    ///
    /// The whole batch is evaluated at a single instant, so a key cannot
    /// expire partway through. Each `remove` must find a live value, either
    /// already in the store or put by an earlier operation in the same
    /// batch. If one doesn't, this returns [`BatchError::RemoveMissing`]
    /// naming the key and its position, and the store is left unchanged.
    pub fn apply(&mut self, batch: Batch) -> Result<(), BatchError> {
        let now = self.clock.now_millis();

        // Pass 1: validate against the store plus the batch's own effects,
        // without mutating anything. `overlay` records whether each key the
        // batch has touched so far is live.
        let mut overlay: HashMap<&str, bool> = HashMap::new();
        for (index, op) in batch.ops.iter().enumerate() {
            match op {
                Op::Put { key, .. } => {
                    overlay.insert(key, true);
                }
                Op::Remove { key } => {
                    let live = overlay
                        .get(key.as_str())
                        .copied()
                        .unwrap_or_else(|| self.entries.get(key).is_some_and(|e| e.is_live(now)));
                    if !live {
                        return Err(BatchError::RemoveMissing { key: key.clone(), index });
                    }
                    overlay.insert(key, false);
                }
            }
        }

        // Pass 2: every operation is known to succeed; nothing below can fail.
        for op in batch.ops {
            match op {
                Op::Put { key, value } => {
                    self.entries.insert(key, Entry { value, expires_at: None });
                }
                Op::Remove { key } => {
                    self.entries.remove(&key);
                }
            }
        }
        Ok(())
    }

    /// Writes every live key, its value, and its *remaining* TTL to `path`.
    /// Expired keys are not written. See [`Store::load`].
    ///
    /// The write is atomic: data goes to `<path>.tmp` first, is flushed to
    /// disk, and is then renamed over `path`, so a crash mid-save leaves the
    /// previous file intact. Two concurrent saves to the same path from
    /// different stores are not supported.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), PersistError> {
        let now = self.clock.now_millis();
        let mut records: Vec<Record> = self
            .entries
            .iter()
            .filter(|(_, e)| e.is_live(now))
            .map(|(k, e)| Record {
                key: k.clone(),
                value: e.value.clone(),
                // Live implies `at > now`, so this is always >= 1.
                ttl_ms: e.expires_at.map(|at| at - now),
            })
            .collect();
        records.sort_unstable_by(|a, b| a.key.cmp(&b.key)); // deterministic output
        write_atomic(path.as_ref(), &persist::encode(&records))
    }

    /// Creates a store from a file written by [`Store::save`], reading time
    /// from `clock`. Each key's remaining TTL restarts from `clock`'s
    /// current time: a key saved with 10 s left expires 10 s after loading.
    ///
    /// Errors distinguish a missing file ([`PersistError::NotFound`]), other
    /// I/O failures ([`PersistError::Io`]), a cut-off file
    /// ([`PersistError::Truncated`]), a damaged or foreign file
    /// ([`PersistError::Corrupt`]), and a newer format
    /// ([`PersistError::UnsupportedVersion`]).
    pub fn load(path: impl AsRef<Path>, clock: C) -> Result<Self, PersistError> {
        let records = persist::decode(&fs::read(path)?)?;
        let now = clock.now_millis();
        let mut entries = HashMap::with_capacity(records.len());
        for r in records {
            let entry = Entry { value: r.value, expires_at: r.ttl_ms.map(|ms| now.saturating_add(ms)) };
            if entries.insert(r.key, entry).is_some() {
                return Err(PersistError::Corrupt("duplicate key".to_owned()));
            }
        }
        Ok(Self { clock, entries })
    }
}

fn write_atomic(path: &Path, data: &[u8]) -> Result<(), PersistError> {
    let mut tmp_name = OsString::from(path.as_os_str());
    tmp_name.push(".tmp");
    let tmp = PathBuf::from(tmp_name);

    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(result?)
}

/// Converts a TTL to whole milliseconds, rounding up and saturating.
fn ttl_millis(ttl: Duration) -> u64 {
    let ms = ttl.as_nanos().div_ceil(1_000_000);
    u64::try_from(ms).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{ManualClock, SystemClock};

    fn store() -> (Store<ManualClock>, ManualClock) {
        let clock = ManualClock::new();
        (Store::new(clock.clone()), clock)
    }

    #[test]
    fn set_and_get() {
        let (mut s, _) = store();
        assert_eq!(s.get("a"), None);
        s.set("a", b"1".to_vec());
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn empty_key_and_value_are_valid() {
        let (mut s, _) = store();
        s.set("", Vec::new());
        assert_eq!(s.get(""), Some(Vec::new()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn set_without_ttl_never_expires() {
        let (mut s, c) = store();
        s.set("a", b"1".to_vec());
        c.advance_millis(u64::MAX / 2);
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
    }

    #[test]
    fn ttl_expires_exactly_at_deadline() {
        let (mut s, c) = store();
        c.advance_millis(1_000);
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_millis(100));
        c.advance_millis(99);
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.len(), 1);
        c.advance_millis(1);
        assert_eq!(s.get("a"), None);
        assert_eq!(s.len(), 0);
        assert!(s.is_empty());
    }

    #[test]
    fn zero_ttl_is_immediately_expired() {
        let (mut s, _) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::ZERO);
        assert_eq!(s.get("a"), None);
        assert_eq!(s.len(), 0);
    }

    #[test]
    fn sub_millisecond_ttl_rounds_up() {
        let (mut s, c) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_micros(1));
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        c.advance_millis(1);
        assert_eq!(s.get("a"), None);
    }

    #[test]
    fn huge_ttl_saturates_instead_of_overflowing() {
        let (mut s, c) = store();
        c.advance_millis(10);
        s.set_with_ttl("a", b"1".to_vec(), Duration::MAX);
        c.advance_millis(u64::MAX / 2);
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
    }

    #[test]
    fn overwrite_replaces_value_and_clears_ttl() {
        let (mut s, c) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_millis(10));
        s.set("a", b"2".to_vec());
        c.advance_millis(100);
        assert_eq!(s.get("a"), Some(b"2".to_vec()));
    }

    #[test]
    fn overwrite_adds_ttl_to_persistent_key() {
        let (mut s, c) = store();
        s.set("a", b"1".to_vec());
        s.set_with_ttl("a", b"2".to_vec(), Duration::from_millis(10));
        assert_eq!(s.get("a"), Some(b"2".to_vec()));
        c.advance_millis(10);
        assert_eq!(s.get("a"), None);
    }

    #[test]
    fn overwrite_resets_ttl_from_new_set_time() {
        let (mut s, c) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_millis(10));
        c.advance_millis(8);
        s.set_with_ttl("a", b"2".to_vec(), Duration::from_millis(10));
        c.advance_millis(8);
        assert_eq!(s.get("a"), Some(b"2".to_vec()));
        c.advance_millis(2);
        assert_eq!(s.get("a"), None);
    }

    #[test]
    fn overwrite_revives_expired_key() {
        let (mut s, c) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_millis(10));
        c.advance_millis(10);
        assert_eq!(s.get("a"), None);
        s.set("a", b"2".to_vec());
        assert_eq!(s.get("a"), Some(b"2".to_vec()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn delete_reports_only_live_removals() {
        let (mut s, c) = store();
        assert!(!s.delete("missing"));

        s.set("live", b"1".to_vec());
        assert!(s.delete("live"));
        assert!(!s.delete("live"));
        assert_eq!(s.get("live"), None);

        s.set_with_ttl("dead", b"1".to_vec(), Duration::from_millis(5));
        c.advance_millis(5);
        assert!(!s.delete("dead"));
        assert_eq!(s.purge_expired(), 0, "delete should drop the expired entry");
    }

    #[test]
    fn len_counts_only_live_keys() {
        let (mut s, c) = store();
        s.set("forever", b"x".to_vec());
        s.set_with_ttl("short", b"x".to_vec(), Duration::from_millis(5));
        s.set_with_ttl("long", b"x".to_vec(), Duration::from_millis(50));
        assert_eq!(s.len(), 3);
        c.advance_millis(5);
        assert_eq!(s.len(), 2);
        c.advance_millis(45);
        assert_eq!(s.len(), 1);
        s.delete("forever");
        assert_eq!(s.len(), 0);
    }

    #[test]
    fn purge_expired_removes_only_dead_entries() {
        let (mut s, c) = store();
        s.set("keep", b"x".to_vec());
        s.set_with_ttl("drop1", b"x".to_vec(), Duration::from_millis(1));
        s.set_with_ttl("drop2", b"x".to_vec(), Duration::from_millis(1));
        s.set_with_ttl("later", b"x".to_vec(), Duration::from_millis(10));
        c.advance_millis(1);
        assert_eq!(s.purge_expired(), 2);
        assert_eq!(s.len(), 2);
        assert_eq!(s.get("keep"), Some(b"x".to_vec()));
        assert_eq!(s.get("later"), Some(b"x".to_vec()));
    }

    #[test]
    fn get_returns_independent_copy() {
        let (mut s, _) = store();
        s.set("a", b"1".to_vec());
        let mut v = s.get("a").unwrap();
        v.push(b'2');
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
    }

    #[test]
    fn works_with_system_clock() {
        let mut s = Store::new(SystemClock);
        s.set("a", b"1".to_vec());
        s.set_with_ttl("b", b"2".to_vec(), Duration::from_secs(3600));
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.get("b"), Some(b"2".to_vec()));
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn store_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Store<SystemClock>>();
        assert_send_sync::<Store<ManualClock>>();
    }

    // ---- persistence ----

    /// A fresh directory under the system temp dir, removed on drop.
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

    #[test]
    fn save_load_round_trips_arbitrary_keys_and_values() {
        let dir = TempDir::new("round-trip");
        let path = dir.file("db");
        let (mut s, _) = store();
        let all_bytes: Vec<u8> = (0..=255).collect();
        let keys = ["", "plain", "with space", "nul\0inside", "new\nline", "ünïcödé", "🦀🔑", "\u{FEFF}bom"];
        for (i, k) in keys.iter().enumerate() {
            let mut v = all_bytes.clone();
            v.rotate_left(i);
            s.set(*k, v);
        }
        s.set("empty-value", Vec::new());
        s.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.len(), s.len());
        for k in keys.iter().copied().chain(["empty-value"]) {
            assert_eq!(loaded.get(k), s.get(k), "key {k:?}");
        }
    }

    #[test]
    fn loaded_ttl_counts_from_load_time() {
        let dir = TempDir::new("ttl");
        let path = dir.file("db");
        let (mut s, c) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_secs(30));
        s.set("forever", b"f".to_vec());
        c.advance_millis(20_000); // 10 s left
        s.save(&path).unwrap();

        // The loading clock is at an unrelated time; only remaining TTL matters.
        let c2 = ManualClock::new();
        c2.advance_millis(5_000_000);
        let loaded = Store::load(&path, c2.clone()).unwrap();
        c2.advance_millis(9_999);
        assert_eq!(loaded.get("a"), Some(b"1".to_vec()));
        c2.advance_millis(1);
        assert_eq!(loaded.get("a"), None);
        c2.advance_millis(u64::MAX / 4);
        assert_eq!(loaded.get("forever"), Some(b"f".to_vec()));
    }

    #[test]
    fn expired_keys_are_not_saved() {
        let dir = TempDir::new("expired");
        let path = dir.file("db");
        let (mut s, c) = store();
        s.set_with_ttl("gone", b"x".to_vec(), Duration::from_millis(5));
        s.set("kept", b"y".to_vec());
        c.advance_millis(5);
        s.save(&path).unwrap();
        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded.entries.len(), 1, "expired entry must not be in the file");
        assert_eq!(loaded.get("kept"), Some(b"y".to_vec()));
    }

    #[test]
    fn empty_store_round_trips() {
        let dir = TempDir::new("empty");
        let path = dir.file("db");
        Store::new(ManualClock::new()).save(&path).unwrap();
        assert!(Store::load(&path, ManualClock::new()).unwrap().is_empty());
    }

    #[test]
    fn save_overwrites_and_leaves_no_temp_file() {
        let dir = TempDir::new("overwrite");
        let path = dir.file("db");
        let (mut s, _) = store();
        s.set("a", b"1".to_vec());
        s.save(&path).unwrap();
        s.delete("a");
        s.set("b", b"2".to_vec());
        s.save(&path).unwrap();
        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.get("a"), None);
        assert_eq!(loaded.get("b"), Some(b"2".to_vec()));
        let names: Vec<_> = fs::read_dir(&dir.0).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, vec![OsString::from("db")]);
    }

    #[test]
    fn load_missing_file_is_not_found() {
        let dir = TempDir::new("missing");
        let err = Store::load(dir.file("nope"), ManualClock::new()).unwrap_err();
        assert!(matches!(err, PersistError::NotFound(_)), "{err:?}");
    }

    #[test]
    fn save_into_missing_directory_is_not_found() {
        let dir = TempDir::new("missing-dir");
        let err = Store::new(ManualClock::new()).save(dir.file("no/such/dir/db")).unwrap_err();
        assert!(matches!(err, PersistError::NotFound(_)), "{err:?}");
    }

    #[test]
    fn load_directory_is_io_error() {
        let dir = TempDir::new("is-dir");
        let err = Store::load(&dir.0, ManualClock::new()).unwrap_err();
        assert!(matches!(err, PersistError::Io(_)), "{err:?}");
    }

    #[test]
    fn load_truncated_file_is_truncated() {
        let dir = TempDir::new("truncated");
        let path = dir.file("db");
        let (mut s, _) = store();
        s.set("key", vec![7; 100]);
        s.save(&path).unwrap();
        let bytes = fs::read(&path).unwrap();
        for cut in [0, 3, 10, bytes.len() / 2, bytes.len() - 1] {
            fs::write(&path, &bytes[..cut]).unwrap();
            let err = Store::load(&path, ManualClock::new()).unwrap_err();
            assert!(matches!(err, PersistError::Truncated), "cut {cut}: {err:?}");
        }
    }

    #[test]
    fn load_corrupted_file_is_corrupt() {
        let dir = TempDir::new("corrupt");
        let path = dir.file("db");
        let (mut s, _) = store();
        s.set("key", vec![7; 100]);
        s.save(&path).unwrap();
        let mut bytes = fs::read(&path).unwrap();
        let mid = bytes.len() - 50;
        bytes[mid] ^= 0x40;
        fs::write(&path, &bytes).unwrap();
        let err = Store::load(&path, ManualClock::new()).unwrap_err();
        assert!(matches!(err, PersistError::Corrupt(_)), "{err:?}");

        fs::write(&path, b"definitely not a kvlite file").unwrap();
        let err = Store::load(&path, ManualClock::new()).unwrap_err();
        assert!(matches!(err, PersistError::Corrupt(_)), "{err:?}");
    }

    #[test]
    fn load_rejects_duplicate_keys() {
        let dir = TempDir::new("dup");
        let path = dir.file("db");
        let rec = Record { key: "k".into(), value: b"v".to_vec(), ttl_ms: None };
        fs::write(&path, persist::encode(&[rec.clone(), rec])).unwrap();
        let err = Store::load(&path, ManualClock::new()).unwrap_err();
        assert!(matches!(err, PersistError::Corrupt(_)), "{err:?}");
    }

    #[test]
    fn persist_error_is_a_std_error_with_source() {
        use std::error::Error;
        let dir = TempDir::new("source");
        let err = Store::load(dir.file("nope"), ManualClock::new()).unwrap_err();
        assert!(err.source().is_some());
        assert!(err.to_string().contains("not found"));
        fn assert_bounds<E: Error + Send + Sync + 'static>() {}
        assert_bounds::<PersistError>();
    }

    // ---- batches ----

    /// Snapshot of every entry, including expired ones, for "unchanged" checks.
    fn snapshot(s: &Store<ManualClock>) -> Vec<(String, Vec<u8>, Option<u64>)> {
        let mut v: Vec<_> = s.entries.iter().map(|(k, e)| (k.clone(), e.value.clone(), e.expires_at)).collect();
        v.sort();
        v
    }

    #[test]
    fn empty_batch_is_a_no_op() {
        let (mut s, _) = store();
        s.set("a", b"1".to_vec());
        let before = snapshot(&s);
        s.apply(Batch::new()).unwrap();
        assert_eq!(snapshot(&s), before);
    }

    #[test]
    fn batch_applies_puts_and_removes() {
        let (mut s, _) = store();
        s.set("old", b"x".to_vec());
        let mut b = Batch::new();
        b.put("a", b"1".to_vec()).put("b", b"2".to_vec()).remove("old");
        assert_eq!(b.len(), 3);
        s.apply(b).unwrap();
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.get("b"), Some(b"2".to_vec()));
        assert_eq!(s.get("old"), None);
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn batch_applies_in_order() {
        let (mut s, _) = store();
        let mut b = Batch::new();
        b.put("k", b"1".to_vec()).put("k", b"2".to_vec());
        b.put("gone", b"x".to_vec()).remove("gone");
        b.put("back", b"x".to_vec()).remove("back").put("back", b"y".to_vec());
        s.apply(b).unwrap();
        assert_eq!(s.get("k"), Some(b"2".to_vec()));
        assert_eq!(s.get("gone"), None);
        assert_eq!(s.get("back"), Some(b"y".to_vec()));
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn batch_put_replaces_ttl() {
        let (mut s, c) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_millis(10));
        let mut b = Batch::new();
        b.put("a", b"2".to_vec());
        s.apply(b).unwrap();
        c.advance_millis(100);
        assert_eq!(s.get("a"), Some(b"2".to_vec()));
    }

    #[test]
    fn removing_missing_key_fails_and_leaves_store_unchanged() {
        let (mut s, c) = store();
        s.set("keep", b"k".to_vec());
        s.set("doomed", b"d".to_vec());
        s.set_with_ttl("ttl", b"t".to_vec(), Duration::from_millis(50));
        c.advance_millis(10);
        let before = snapshot(&s);

        let mut b = Batch::new();
        b.put("new", b"n".to_vec()) // would be added
            .put("keep", b"changed".to_vec()) // would be overwritten
            .remove("doomed") // would be removed
            .remove("missing") // fails here
            .put("after", b"a".to_vec());
        let err = s.apply(b).unwrap_err();
        assert_eq!(err, BatchError::RemoveMissing { key: "missing".into(), index: 3 });
        assert_eq!(err.key(), "missing");
        assert!(err.to_string().contains("\"missing\""));
        assert_eq!(snapshot(&s), before);
        assert_eq!(s.get("keep"), Some(b"k".to_vec()));
        assert_eq!(s.get("doomed"), Some(b"d".to_vec()));
        assert_eq!(s.get("new"), None);
    }

    #[test]
    fn removing_expired_key_fails() {
        let (mut s, c) = store();
        s.set_with_ttl("e", b"x".to_vec(), Duration::from_millis(5));
        c.advance_millis(5);
        let before = snapshot(&s);
        let mut b = Batch::new();
        b.put("a", b"1".to_vec()).remove("e");
        assert_eq!(s.apply(b).unwrap_err(), BatchError::RemoveMissing { key: "e".into(), index: 1 });
        assert_eq!(snapshot(&s), before, "expired entry must not even be cleaned up");
    }

    #[test]
    fn removing_same_key_twice_fails_on_second() {
        let (mut s, _) = store();
        s.set("a", b"1".to_vec());
        let before = snapshot(&s);
        let mut b = Batch::new();
        b.remove("a").remove("a");
        assert_eq!(s.apply(b).unwrap_err(), BatchError::RemoveMissing { key: "a".into(), index: 1 });
        assert_eq!(snapshot(&s), before);
    }

    #[test]
    fn remove_of_key_put_earlier_in_batch_succeeds() {
        let (mut s, _) = store();
        let mut b = Batch::new();
        b.put("a", b"1".to_vec()).remove("a");
        s.apply(b).unwrap();
        assert!(s.is_empty());
    }

    #[test]
    fn first_failing_remove_is_reported() {
        let (mut s, _) = store();
        let mut b = Batch::new();
        b.remove("x").remove("y");
        assert_eq!(s.apply(b).unwrap_err().key(), "x");
    }

    #[test]
    fn failed_batch_does_not_affect_later_batches() {
        let (mut s, _) = store();
        let mut bad = Batch::new();
        bad.put("a", b"1".to_vec()).remove("nope");
        assert!(s.apply(bad).is_err());
        let mut good = Batch::new();
        good.put("b", b"2".to_vec());
        s.apply(good).unwrap();
        assert_eq!(s.get("a"), None);
        assert_eq!(s.get("b"), Some(b"2".to_vec()));
    }
}
