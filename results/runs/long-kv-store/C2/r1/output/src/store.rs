//! The in-memory [`Store`].

use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use std::time::Duration;

use crate::batch::{ApplyError, Batch, Op};
use crate::clock::Clock;
use crate::persist::{self, LoadError, SaveError};

/// A stored value and the instant (in clock milliseconds) at which it expires.
#[derive(Debug, Clone)]
struct Entry {
    value: Vec<u8>,
    /// `None` means the entry never expires.
    expires_at: Option<u64>,
}

impl Entry {
    fn is_live(&self, now: u64) -> bool {
        self.expires_at.is_none_or(|deadline| now < deadline)
    }
}

/// An in-memory key-value store with optional per-key expiry.
///
/// Keys are strings and values are byte vectors. A value set with
/// [`set_with_ttl`](Self::set_with_ttl) stops being visible once the clock
/// reaches `set time + ttl`; from then on it behaves exactly like a missing
/// key.
///
/// Expired entries are hidden immediately but their memory is only reclaimed
/// when the key is overwritten or deleted, or when
/// [`purge_expired`](Self::purge_expired) is called. Long-running embedders
/// that write many short-lived keys should call it periodically.
///
/// # Examples
///
/// ```
/// use kvlite::Store;
/// use kvlite::clock::SystemClock;
///
/// let mut store = Store::new(SystemClock);
/// store.set("greeting", b"hello".to_vec());
/// assert_eq!(store.get("greeting"), Some(b"hello".to_vec()));
/// assert!(store.delete("greeting"));
/// assert!(store.is_empty());
/// ```
pub struct Store<C> {
    clock: C,
    entries: HashMap<String, Entry>,
}

impl<C: Clock> Store<C> {
    /// Creates an empty store that reads time from `clock`.
    pub fn new(clock: C) -> Self {
        Self { clock, entries: HashMap::new() }
    }

    /// Stores `value` under `key` with no expiry.
    ///
    /// Replaces any existing value and clears any previous expiry.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.insert(key.into(), value.into(), None);
    }

    /// Stores `value` under `key`, expiring `ttl` after now.
    ///
    /// Replaces any existing value and its expiry. The clock has millisecond
    /// resolution, so `ttl` is rounded *up* to the next whole millisecond: a
    /// value never expires earlier than requested. A zero `ttl` stores a value
    /// that is already expired. A `ttl` too large to represent is treated as
    /// expiring at the end of the clock's range.
    pub fn set_with_ttl(
        &mut self,
        key: impl Into<String>,
        value: impl Into<Vec<u8>>,
        ttl: Duration,
    ) {
        let deadline = self.clock.now_millis().saturating_add(ttl_millis_ceil(ttl));
        self.insert(key.into(), value.into(), Some(deadline));
    }

    /// Returns a copy of the value stored under `key`, or `None` if the key is
    /// missing or expired.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let now = self.clock.now_millis();
        self.entries.get(key).filter(|e| e.is_live(now)).map(|e| e.value.clone())
    }

    /// Removes `key`, returning `true` if a live (unexpired) value was removed.
    ///
    /// An expired entry is still removed, but this returns `false` for it.
    pub fn delete(&mut self, key: &str) -> bool {
        let now = self.clock.now_millis();
        self.entries.remove(key).is_some_and(|e| e.is_live(now))
    }

    /// Returns the number of live (unexpired) keys.
    ///
    /// This walks every stored entry, so it is `O(n)` in the number of
    /// entries, including expired ones not yet purged.
    #[must_use]
    pub fn len(&self) -> usize {
        let now = self.clock.now_millis();
        self.entries.values().filter(|e| e.is_live(now)).count()
    }

    /// Returns `true` if there are no live keys.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        let now = self.clock.now_millis();
        !self.entries.values().any(|e| e.is_live(now))
    }

    /// Frees the memory held by expired entries.
    ///
    /// This never changes what [`get`](Self::get) or [`len`](Self::len)
    /// report; it only reclaims space.
    pub fn purge_expired(&mut self) {
        let now = self.clock.now_millis();
        self.entries.retain(|_, e| e.is_live(now));
    }

    /// Writes every live key, its value, and its remaining time-to-live to
    /// the file at `path`, replacing the file if it exists.
    ///
    /// Remaining time-to-live is measured against this store's clock at the
    /// moment of saving, so the file does not depend on the clock's origin.
    /// Expired keys are not written.
    ///
    /// The file is written to a temporary sibling and then renamed into
    /// place, so a crash or error mid-save leaves any previous file intact.
    /// The file format is described in the [crate docs](crate#file-format-version-1).
    ///
    /// # Errors
    ///
    /// Returns [`SaveError`] if the file cannot be created, written, flushed,
    /// or renamed into place.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), SaveError> {
        persist::write_atomic(path.as_ref(), &self.encode())
    }

    /// Serializes all live entries into a complete file image, as of now.
    pub(crate) fn encode(&self) -> Vec<u8> {
        let now = self.clock.now_millis();
        let records = self.entries.iter().filter(|(_, e)| e.is_live(now)).map(|(k, e)| {
            let remaining = e.expires_at.map(|deadline| deadline - now);
            (k.as_str(), e.value.as_slice(), remaining)
        });
        persist::encode(records)
    }

    /// Creates a store from a file written by [`save`](Self::save), reading
    /// time from `clock`.
    ///
    /// A key saved with `t` milliseconds left expires `t` milliseconds after
    /// it is loaded, as measured by `clock`. Time spent while the data sat on
    /// disk is not counted.
    ///
    /// # Errors
    ///
    /// Returns [`LoadError`]; its `is_*` methods tell apart a missing file
    /// ([`is_not_found`](LoadError::is_not_found)), another I/O failure
    /// ([`is_io`](LoadError::is_io)), a file that ends early
    /// ([`is_truncated`](LoadError::is_truncated)), a damaged or foreign file
    /// ([`is_corrupt`](LoadError::is_corrupt)), and a file from a newer format
    /// ([`is_unsupported_version`](LoadError::is_unsupported_version)).
    pub fn load(path: impl AsRef<Path>, clock: C) -> Result<Self, LoadError> {
        let records = persist::read(path.as_ref())?;
        let now = clock.now_millis();
        let entries = records
            .into_iter()
            .map(|(key, value, ttl)| {
                (key, Entry { value, expires_at: ttl.map(|t| now.saturating_add(t)) })
            })
            .collect();
        Ok(Self { clock, entries })
    }

    /// Applies every change in `batch`, in order, or none of them.
    ///
    /// The whole batch is evaluated at a single instant: the clock is read
    /// once, so no key can expire part-way through. A
    /// [`put`](Batch::put) behaves like [`set`](Self::set). A
    /// [`remove`](Batch::remove) requires the key to have a live value at that
    /// point in the batch, counting earlier changes in the same batch; so
    /// `put("k")` then `remove("k")` succeeds even if `k` was absent, while
    /// removing the same key twice fails.
    ///
    /// # Errors
    ///
    /// Returns [`ApplyError`] if a remove targets a key with no live value.
    /// The error names the key and its position in the batch, and the store
    /// is left exactly as it was.
    pub fn apply(&mut self, batch: Batch) -> Result<(), ApplyError> {
        let now = self.clock.now_millis();

        // Pass 1: check every change against the store plus the effects of
        // earlier changes, without mutating anything.
        let mut overlay: HashMap<&str, bool> = HashMap::new();
        for (index, op) in batch.ops.iter().enumerate() {
            match op {
                Op::Put(key, _) => {
                    overlay.insert(key, true);
                }
                Op::Remove(key) => {
                    let live = overlay
                        .get(key.as_str())
                        .copied()
                        .unwrap_or_else(|| self.entries.get(key).is_some_and(|e| e.is_live(now)));
                    if !live {
                        return Err(ApplyError::missing_key(key.clone(), index));
                    }
                    overlay.insert(key, false);
                }
            }
        }
        drop(overlay);

        // Pass 2: every change is known to succeed, so apply them.
        for op in batch.ops {
            match op {
                Op::Put(key, value) => self.insert(key, value, None),
                Op::Remove(key) => {
                    self.entries.remove(&key);
                }
            }
        }
        Ok(())
    }

    fn insert(&mut self, key: String, value: Vec<u8>, expires_at: Option<u64>) {
        self.entries.insert(key, Entry { value, expires_at });
    }
}

// Manual impl so `Store` is `Debug` even when the clock isn't, and so stored
// values (which may be sensitive) are never written to logs.
impl<C> fmt::Debug for Store<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store").field("entries", &self.entries.len()).finish_non_exhaustive()
    }
}

/// Converts `ttl` to whole milliseconds, rounding up and saturating at `u64::MAX`.
fn ttl_millis_ceil(ttl: Duration) -> u64 {
    let millis = ttl.as_nanos().div_ceil(1_000_000);
    u64::try_from(millis).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{ManualClock, SystemClock};

    fn store() -> (ManualClock, Store<ManualClock>) {
        let clock = ManualClock::new();
        (clock.clone(), Store::new(clock))
    }

    #[test]
    fn new_store_is_empty() {
        let (_, s) = store();
        assert_eq!(s.len(), 0);
        assert!(s.is_empty());
        assert_eq!(s.get("missing"), None);
    }

    #[test]
    fn set_then_get() {
        let (_, mut s) = store();
        s.set("a", b"1".to_vec());
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn accepts_owned_and_borrowed_inputs() {
        let (_, mut s) = store();
        s.set(String::from("owned"), vec![1, 2]);
        s.set("borrowed", &b"xy"[..]);
        assert_eq!(s.get("owned"), Some(vec![1, 2]));
        assert_eq!(s.get("borrowed"), Some(b"xy".to_vec()));
    }

    #[test]
    fn empty_key_and_value_are_valid() {
        let (_, mut s) = store();
        s.set("", Vec::new());
        assert_eq!(s.get(""), Some(Vec::new()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn set_without_ttl_never_expires() {
        let (clock, mut s) = store();
        s.set("a", b"1".to_vec());
        clock.advance_millis(u64::MAX / 2);
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
    }

    #[test]
    fn ttl_expires_exactly_at_deadline() {
        let (clock, mut s) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_millis(100));
        clock.advance_millis(99);
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.len(), 1);
        clock.advance_millis(1);
        assert_eq!(s.get("a"), None);
        assert_eq!(s.len(), 0);
        assert!(s.is_empty());
    }

    #[test]
    fn ttl_is_relative_to_set_time() {
        let (clock, mut s) = store();
        clock.advance_millis(1_000);
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_millis(50));
        clock.advance_millis(49);
        assert!(s.get("a").is_some());
        clock.advance_millis(1);
        assert!(s.get("a").is_none());
    }

    #[test]
    fn zero_ttl_is_immediately_expired() {
        let (_, mut s) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::ZERO);
        assert_eq!(s.get("a"), None);
        assert_eq!(s.len(), 0);
    }

    #[test]
    fn sub_millisecond_ttl_rounds_up() {
        let (clock, mut s) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_micros(1));
        assert!(s.get("a").is_some());
        clock.advance_millis(1);
        assert!(s.get("a").is_none());

        s.set_with_ttl("b", b"1".to_vec(), Duration::from_micros(1_500));
        clock.advance_millis(1);
        assert!(s.get("b").is_some());
        clock.advance_millis(1);
        assert!(s.get("b").is_none());
    }

    #[test]
    fn huge_ttl_saturates_instead_of_overflowing() {
        let (clock, mut s) = store();
        clock.advance_millis(10);
        s.set_with_ttl("a", b"1".to_vec(), Duration::MAX);
        clock.advance_millis(u64::MAX / 2);
        assert!(s.get("a").is_some());
    }

    #[test]
    fn overwrite_replaces_value() {
        let (_, mut s) = store();
        s.set("a", b"1".to_vec());
        s.set("a", b"2".to_vec());
        assert_eq!(s.get("a"), Some(b"2".to_vec()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn set_clears_previous_ttl() {
        let (clock, mut s) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_millis(10));
        s.set("a", b"2".to_vec());
        clock.advance_millis(1_000);
        assert_eq!(s.get("a"), Some(b"2".to_vec()));
    }

    #[test]
    fn set_with_ttl_replaces_previous_ttl() {
        let (clock, mut s) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_millis(10));
        clock.advance_millis(5);
        s.set_with_ttl("a", b"2".to_vec(), Duration::from_millis(100));
        clock.advance_millis(50);
        assert_eq!(s.get("a"), Some(b"2".to_vec()));
        clock.advance_millis(55);
        assert_eq!(s.get("a"), None);
    }

    #[test]
    fn set_with_ttl_adds_expiry_to_permanent_key() {
        let (clock, mut s) = store();
        s.set("a", b"1".to_vec());
        s.set_with_ttl("a", b"2".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        assert_eq!(s.get("a"), None);
    }

    #[test]
    fn set_revives_expired_key() {
        let (clock, mut s) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        s.set("a", b"2".to_vec());
        assert_eq!(s.get("a"), Some(b"2".to_vec()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn delete_live_key() {
        let (_, mut s) = store();
        s.set("a", b"1".to_vec());
        assert!(s.delete("a"));
        assert_eq!(s.get("a"), None);
        assert!(!s.delete("a"));
    }

    #[test]
    fn delete_missing_key() {
        let (_, mut s) = store();
        assert!(!s.delete("nope"));
    }

    #[test]
    fn delete_expired_key_returns_false() {
        let (clock, mut s) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        assert!(!s.delete("a"));
        assert!(s.entries.is_empty(), "expired entry should still be removed");
    }

    #[test]
    fn len_counts_only_live_keys() {
        let (clock, mut s) = store();
        s.set("permanent", b"p".to_vec());
        s.set_with_ttl("short", b"s".to_vec(), Duration::from_millis(10));
        s.set_with_ttl("long", b"l".to_vec(), Duration::from_millis(100));
        assert_eq!(s.len(), 3);
        clock.advance_millis(10);
        assert_eq!(s.len(), 2);
        clock.advance_millis(90);
        assert_eq!(s.len(), 1);
        assert!(!s.is_empty());
    }

    #[test]
    fn purge_expired_frees_only_expired_entries() {
        let (clock, mut s) = store();
        s.set("permanent", b"p".to_vec());
        s.set_with_ttl("short", b"s".to_vec(), Duration::from_millis(10));
        s.set_with_ttl("long", b"l".to_vec(), Duration::from_millis(100));
        clock.advance_millis(10);
        s.purge_expired();
        assert_eq!(s.entries.len(), 2);
        assert_eq!(s.len(), 2);
        assert!(s.get("permanent").is_some());
        assert!(s.get("long").is_some());
    }

    #[test]
    fn get_returns_independent_copy() {
        let (_, mut s) = store();
        s.set("a", b"1".to_vec());
        let mut v = s.get("a").unwrap();
        v.push(b'!');
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
    }

    #[test]
    fn debug_does_not_leak_values() {
        let (_, mut s) = store();
        s.set("secret-key", b"secret-value".to_vec());
        let out = format!("{s:?}");
        assert!(!out.contains("secret"), "{out}");
        assert!(out.contains("entries: 1"), "{out}");
    }

    #[test]
    fn works_with_system_clock() {
        let mut s = Store::new(SystemClock);
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_secs(3_600));
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
    }

    #[test]
    fn store_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Store<SystemClock>>();
        assert_send_sync::<Store<ManualClock>>();
    }

    // --- persistence -------------------------------------------------------

    /// A unique scratch directory, removed when dropped.
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static N: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "kvlite-test-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn file(&self, name: &str) -> std::path::PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn save_load_round_trips_arbitrary_keys_and_values() {
        let dir = TempDir::new();
        let path = dir.file("store.kv");
        let all_bytes: Vec<u8> = (0..=255).collect();
        let keys = ["", "plain", "with space", "new\nline", "nul\0byte", "ключ", "🦀", "a=b;c\"d'"];
        let (_, mut s) = store();
        for (i, k) in keys.iter().enumerate() {
            let mut v = all_bytes.clone();
            v.rotate_left(i);
            s.set(*k, v);
        }
        s.set("empty-value", Vec::new());
        s.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.len(), keys.len() + 1);
        for (i, k) in keys.iter().enumerate() {
            let mut v = all_bytes.clone();
            v.rotate_left(i);
            assert_eq!(loaded.get(k), Some(v), "key {k:?}");
        }
        assert_eq!(loaded.get("empty-value"), Some(Vec::new()));
    }

    #[test]
    fn remaining_ttl_restarts_from_load_time() {
        let dir = TempDir::new();
        let path = dir.file("store.kv");
        let (clock, mut s) = store();
        s.set_with_ttl("k", b"v".to_vec(), Duration::from_secs(30));
        clock.advance_millis(20_000); // 10 s left
        s.save(&path).unwrap();

        // A fresh clock with a very different origin than the saving one.
        let load_clock = ManualClock::new();
        load_clock.advance_millis(5_000_000);
        let loaded = Store::load(&path, load_clock.clone()).unwrap();
        load_clock.advance_millis(9_999);
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
        load_clock.advance_millis(1);
        assert_eq!(loaded.get("k"), None);
    }

    #[test]
    fn ttl_does_not_tick_while_on_disk() {
        let dir = TempDir::new();
        let path = dir.file("store.kv");
        let (clock, mut s) = store();
        s.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(100));
        s.save(&path).unwrap();
        clock.advance_millis(1_000); // the original has expired...
        assert_eq!(s.get("k"), None);
        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.get("k"), Some(b"v".to_vec())); // ...but the saved copy has 100 ms
    }

    #[test]
    fn permanent_keys_stay_permanent_after_load() {
        let dir = TempDir::new();
        let path = dir.file("store.kv");
        let (_, mut s) = store();
        s.set("k", b"v".to_vec());
        s.save(&path).unwrap();
        let clock = ManualClock::new();
        let loaded = Store::load(&path, clock.clone()).unwrap();
        clock.advance_millis(u64::MAX / 2);
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn expired_keys_are_not_saved() {
        let dir = TempDir::new();
        let path = dir.file("store.kv");
        let (clock, mut s) = store();
        s.set("live", b"1".to_vec());
        s.set_with_ttl("dead", b"2".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        s.save(&path).unwrap();
        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded.entries.len(), 1, "expired entry must not be in the file");
        assert_eq!(loaded.get("dead"), None);
    }

    #[test]
    fn empty_store_round_trips() {
        let dir = TempDir::new();
        let path = dir.file("store.kv");
        let (_, s) = store();
        s.save(&path).unwrap();
        assert!(Store::load(&path, ManualClock::new()).unwrap().is_empty());
    }

    #[test]
    fn save_replaces_existing_file_and_leaves_no_temp_files() {
        let dir = TempDir::new();
        let path = dir.file("store.kv");
        let (_, mut s) = store();
        s.set("a", b"1".to_vec());
        s.save(&path).unwrap();
        s.delete("a");
        s.set("b", b"2".to_vec());
        s.save(&path).unwrap();

        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.get("a"), None);
        assert_eq!(loaded.get("b"), Some(b"2".to_vec()));
        let names: Vec<_> =
            std::fs::read_dir(&dir.0).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, vec![std::ffi::OsString::from("store.kv")]);
    }

    #[test]
    fn load_missing_file_is_not_found() {
        let dir = TempDir::new();
        let err = Store::load(dir.file("nope.kv"), ManualClock::new()).unwrap_err();
        assert!(err.is_not_found(), "{err}");
        assert!(!err.is_io() && !err.is_corrupt() && !err.is_truncated());
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn load_directory_is_io_error() {
        let dir = TempDir::new();
        let err = Store::load(&dir.0, ManualClock::new()).unwrap_err();
        assert!(err.is_io(), "{err}");
        assert!(!err.is_not_found());
    }

    #[test]
    fn load_truncated_file_is_truncated() {
        let dir = TempDir::new();
        let path = dir.file("store.kv");
        let (_, mut s) = store();
        s.set("key", vec![7; 100]);
        s.save(&path).unwrap();
        let data = std::fs::read(&path).unwrap();
        for len in [0, 3, 10, data.len() / 2, data.len() - 1] {
            std::fs::write(&path, &data[..len]).unwrap();
            let err = Store::load(&path, ManualClock::new()).unwrap_err();
            assert!(err.is_truncated(), "len {len}: {err}");
        }
    }

    #[test]
    fn load_corrupted_file_is_corrupt() {
        let dir = TempDir::new();
        let path = dir.file("store.kv");
        let (_, mut s) = store();
        s.set("key", vec![7; 100]);
        s.save(&path).unwrap();
        let mut data = std::fs::read(&path).unwrap();
        let last = data.len() - 1;
        data[last] ^= 0x01; // flip a bit inside the value
        std::fs::write(&path, &data).unwrap();
        let err = Store::load(&path, ManualClock::new()).unwrap_err();
        assert!(err.is_corrupt(), "{err}");

        std::fs::write(&path, b"definitely not a kvlite file").unwrap();
        assert!(Store::load(&path, ManualClock::new()).unwrap_err().is_corrupt());
    }

    #[test]
    fn save_into_missing_directory_fails_without_side_effects() {
        let dir = TempDir::new();
        let path = dir.file("no-such-dir").join("store.kv");
        let (_, s) = store();
        let err = s.save(&path).unwrap_err();
        assert_eq!(err.io_error().kind(), std::io::ErrorKind::NotFound);
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn failed_save_keeps_previous_file() {
        let dir = TempDir::new();
        let path = dir.file("store.kv");
        let (_, mut s) = store();
        s.set("old", b"1".to_vec());
        s.save(&path).unwrap();
        // Renaming a file over a non-empty directory fails, so this save
        // fails at its last step, after the temp file was written.
        let blocked = dir.file("blocked");
        std::fs::create_dir(&blocked).unwrap();
        std::fs::write(blocked.join("x"), b"").unwrap();
        s.set("new", b"2".to_vec());
        assert!(s.save(&blocked).is_err());
        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        assert_eq!(loaded.get("new"), None);
        let names: Vec<_> =
            std::fs::read_dir(&dir.0).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 2, "temp file left behind: {names:?}");
    }

    // --- batches -----------------------------------------------------------

    /// Snapshot of everything stored, including expired entries, for checking
    /// that a failed batch changed nothing.
    fn snapshot(s: &Store<ManualClock>) -> Vec<(String, Vec<u8>, Option<u64>)> {
        let mut v: Vec<_> =
            s.entries.iter().map(|(k, e)| (k.clone(), e.value.clone(), e.expires_at)).collect();
        v.sort();
        v
    }

    #[test]
    fn empty_batch_is_a_no_op() {
        let (_, mut s) = store();
        s.set("a", b"1".to_vec());
        let before = snapshot(&s);
        s.apply(Batch::new()).unwrap();
        assert_eq!(snapshot(&s), before);
    }

    #[test]
    fn batch_applies_puts_and_removes() {
        let (_, mut s) = store();
        s.set("a", b"1".to_vec());
        s.set("b", b"2".to_vec());
        let mut batch = Batch::new();
        batch.put("c", b"3".to_vec());
        batch.remove("a");
        batch.put("b", b"22".to_vec());
        assert_eq!(batch.len(), 3);
        s.apply(batch).unwrap();
        assert_eq!(s.get("a"), None);
        assert_eq!(s.get("b"), Some(b"22".to_vec()));
        assert_eq!(s.get("c"), Some(b"3".to_vec()));
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn batch_changes_apply_in_order() {
        let (_, mut s) = store();
        let mut batch = Batch::new();
        batch.put("k", b"1".to_vec());
        batch.put("k", b"2".to_vec());
        batch.remove("k");
        batch.put("k", b"3".to_vec());
        s.apply(batch).unwrap();
        assert_eq!(s.get("k"), Some(b"3".to_vec()));

        let mut batch = Batch::new();
        batch.put("j", b"1".to_vec());
        batch.remove("j");
        s.apply(batch).unwrap();
        assert_eq!(s.get("j"), None);
    }

    #[test]
    fn batch_put_clears_ttl() {
        let (clock, mut s) = store();
        s.set_with_ttl("k", b"1".to_vec(), Duration::from_millis(10));
        let mut batch = Batch::new();
        batch.put("k", b"2".to_vec());
        s.apply(batch).unwrap();
        clock.advance_millis(1_000);
        assert_eq!(s.get("k"), Some(b"2".to_vec()));
    }

    #[test]
    fn removing_missing_key_fails_and_changes_nothing() {
        let (_, mut s) = store();
        s.set("a", b"1".to_vec());
        s.set("b", b"2".to_vec());
        let before = snapshot(&s);

        let mut batch = Batch::new();
        batch.put("a", b"changed".to_vec());
        batch.remove("b");
        batch.put("new", b"x".to_vec());
        batch.remove("missing");
        batch.put("later", b"y".to_vec());
        let err = s.apply(batch).unwrap_err();

        assert_eq!(err.key(), "missing");
        assert_eq!(err.index(), 3);
        assert!(err.to_string().contains("\"missing\""), "{err}");
        assert_eq!(snapshot(&s), before);
    }

    #[test]
    fn removing_expired_key_fails_and_keeps_expired_entry() {
        let (clock, mut s) = store();
        s.set("live", b"1".to_vec());
        s.set_with_ttl("dead", b"2".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        let before = snapshot(&s);

        let mut batch = Batch::new();
        batch.remove("live");
        batch.remove("dead");
        let err = s.apply(batch).unwrap_err();
        assert_eq!(err.key(), "dead");
        assert_eq!(err.index(), 1);
        assert_eq!(snapshot(&s), before);
        assert_eq!(s.get("live"), Some(b"1".to_vec()));
    }

    #[test]
    fn removing_same_key_twice_fails_on_second() {
        let (_, mut s) = store();
        s.set("k", b"1".to_vec());
        let mut batch = Batch::new();
        batch.remove("k");
        batch.remove("k");
        let err = s.apply(batch).unwrap_err();
        assert_eq!((err.key(), err.index()), ("k", 1));
        assert_eq!(s.get("k"), Some(b"1".to_vec()));
    }

    #[test]
    fn removing_key_put_earlier_in_batch_then_failing_later_changes_nothing() {
        let (_, mut s) = store();
        let mut batch = Batch::new();
        batch.put("k", b"1".to_vec());
        batch.remove("k");
        batch.remove("k");
        let err = s.apply(batch).unwrap_err();
        assert_eq!(err.index(), 2);
        assert!(s.entries.is_empty());
    }

    #[test]
    fn put_revives_expired_key_for_later_remove() {
        let (clock, mut s) = store();
        s.set_with_ttl("k", b"1".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        let mut batch = Batch::new();
        batch.put("k", b"2".to_vec());
        batch.remove("k");
        s.apply(batch).unwrap();
        assert_eq!(s.get("k"), None);
        assert!(s.entries.is_empty());
    }

    #[test]
    fn batch_debug_does_not_leak_contents() {
        let mut batch = Batch::new();
        batch.put("secret-key", b"secret-value".to_vec());
        let out = format!("{batch:?}");
        assert!(!out.contains("secret"), "{out}");
        assert!(out.contains("changes: 1"), "{out}");
    }

    #[test]
    fn batch_and_error_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Batch>();
        assert_send_sync::<ApplyError>();
    }
}
