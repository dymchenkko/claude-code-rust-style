//! The in-memory key-value store.

use std::collections::HashMap;
use std::fmt;
use std::time::Duration;

use crate::clock::{Clock, SystemClock};

mod batch;
mod persist;

pub use batch::{ApplyError, Batch};
pub use persist::{LoadError, SaveError};

/// A single stored value and the instant (in clock milliseconds) at which it expires.
#[derive(Clone)]
struct Entry {
    value: Vec<u8>,
    /// `None` means the entry never expires. Otherwise the entry is expired
    /// once the clock reads a time `>=` this value.
    expires_at: Option<u64>,
}

impl Entry {
    fn is_live(&self, now: u64) -> bool {
        self.expires_at.is_none_or(|at| now < at)
    }
}

/// An in-memory map from string keys to byte values, with optional expiry.
///
/// Expiry is measured with the [`Clock`] passed to [`Store::new`]. An entry set
/// with a TTL of `ttl` at time `t` is visible up to, but not including, time
/// `t + ttl`. Expired entries behave exactly as if they were absent.
///
/// Expired entries are not reclaimed by reads (which take `&self`). They are
/// dropped when the key is overwritten or deleted, or in bulk by
/// [`Store::purge_expired`].
///
/// A store can be written to disk with [`Store::save`] and read back with
/// [`Store::load`].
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
/// assert_eq!(store.get("greeting"), None);
/// ```
pub struct Store<C = SystemClock> {
    clock: C,
    entries: HashMap<String, Entry>,
}

impl<C: Clock> Store<C> {
    /// Creates an empty store that reads time from `clock`.
    ///
    /// # Examples
    ///
    /// ```
    /// use kvlite::Store;
    /// use kvlite::clock::ManualClock;
    ///
    /// let store = Store::new(ManualClock::new());
    /// assert!(store.is_empty());
    /// ```
    pub fn new(clock: C) -> Self {
        Self { clock, entries: HashMap::new() }
    }

    /// Stores `value` under `key` with no expiry.
    ///
    /// Replaces any existing value for `key`, including its expiry.
    ///
    /// # Examples
    ///
    /// ```
    /// use kvlite::Store;
    /// use kvlite::clock::SystemClock;
    ///
    /// let mut store = Store::new(SystemClock);
    /// store.set("k", b"v1".to_vec());
    /// store.set("k", b"v2".to_vec());
    /// assert_eq!(store.get("k"), Some(b"v2".to_vec()));
    /// ```
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.insert(key.into(), value.into(), None);
    }

    /// Stores `value` under `key`, expiring `ttl` after now.
    ///
    /// Replaces any existing value for `key`, including its expiry. A zero
    /// `ttl` stores a value that is already expired. Sub-millisecond parts of
    /// `ttl` are rounded up to the next millisecond, so a value never expires
    /// early. TTLs too large to represent never expire in practice.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::time::Duration;
    /// use kvlite::Store;
    /// use kvlite::clock::ManualClock;
    ///
    /// let clock = ManualClock::new();
    /// let mut store = Store::new(clock.clone());
    /// store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
    ///
    /// clock.advance_millis(9);
    /// assert!(store.get("k").is_some());
    /// clock.advance_millis(1);
    /// assert!(store.get("k").is_none());
    /// ```
    pub fn set_with_ttl(
        &mut self,
        key: impl Into<String>,
        value: impl Into<Vec<u8>>,
        ttl: Duration,
    ) {
        let expires_at = self.clock.now_millis().saturating_add(ttl_millis_ceil(ttl));
        self.insert(key.into(), value.into(), Some(expires_at));
    }

    /// Returns a copy of the value stored under `key`, or `None` if it is
    /// missing or expired.
    ///
    /// # Examples
    ///
    /// ```
    /// use kvlite::Store;
    /// use kvlite::clock::SystemClock;
    ///
    /// let mut store = Store::new(SystemClock);
    /// assert_eq!(store.get("k"), None);
    /// store.set("k", b"v".to_vec());
    /// assert_eq!(store.get("k"), Some(b"v".to_vec()));
    /// ```
    #[must_use]
    pub fn get(&self, key: impl AsRef<str>) -> Option<Vec<u8>> {
        let now = self.clock.now_millis();
        self.entries
            .get(key.as_ref())
            .filter(|entry| entry.is_live(now))
            .map(|entry| entry.value.clone())
    }

    /// Removes `key`, returning `true` if it held a live (unexpired) value.
    ///
    /// An expired entry for `key` is also removed, but `false` is returned.
    ///
    /// # Examples
    ///
    /// ```
    /// use kvlite::Store;
    /// use kvlite::clock::SystemClock;
    ///
    /// let mut store = Store::new(SystemClock);
    /// store.set("k", b"v".to_vec());
    /// assert!(store.delete("k"));
    /// assert!(!store.delete("k"));
    /// ```
    pub fn delete(&mut self, key: impl AsRef<str>) -> bool {
        let now = self.clock.now_millis();
        self.entries.remove(key.as_ref()).is_some_and(|entry| entry.is_live(now))
    }

    /// Returns the number of live (unexpired) keys.
    ///
    /// This scans every stored entry, so it is `O(n)` in the number of entries,
    /// including expired ones not yet purged.
    ///
    /// # Examples
    ///
    /// ```
    /// use kvlite::Store;
    /// use kvlite::clock::SystemClock;
    ///
    /// let mut store = Store::new(SystemClock);
    /// store.set("a", b"1".to_vec());
    /// store.set("b", b"2".to_vec());
    /// assert_eq!(store.len(), 2);
    /// ```
    #[must_use]
    pub fn len(&self) -> usize {
        let now = self.clock.now_millis();
        self.entries.values().filter(|entry| entry.is_live(now)).count()
    }

    /// Returns `true` if the store holds no live keys.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        let now = self.clock.now_millis();
        !self.entries.values().any(|entry| entry.is_live(now))
    }

    /// Frees the memory held by expired entries.
    ///
    /// This never changes what [`get`](Self::get) or [`len`](Self::len)
    /// observe; it only reclaims space. Call it periodically if many keys are
    /// written with a TTL and never overwritten or deleted.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::time::Duration;
    /// use kvlite::Store;
    /// use kvlite::clock::ManualClock;
    ///
    /// let clock = ManualClock::new();
    /// let mut store = Store::new(clock.clone());
    /// store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(1));
    /// clock.advance_millis(1);
    /// store.purge_expired();
    /// assert!(store.is_empty());
    /// ```
    pub fn purge_expired(&mut self) {
        let now = self.clock.now_millis();
        self.entries.retain(|_, entry| entry.is_live(now));
    }

    fn insert(&mut self, key: String, value: Vec<u8>, expires_at: Option<u64>) {
        self.entries.insert(key, Entry { value, expires_at });
    }
}

impl<C: Clock + Default> Default for Store<C> {
    fn default() -> Self {
        Self::new(C::default())
    }
}

/// Values may be sensitive, so only the number of stored entries is shown.
impl<C> fmt::Debug for Store<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store").field("stored_entries", &self.entries.len()).finish_non_exhaustive()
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
    use crate::clock::ManualClock;

    fn store() -> (ManualClock, Store<ManualClock>) {
        let clock = ManualClock::new();
        (clock.clone(), Store::new(clock))
    }

    #[test]
    fn get_missing_returns_none() {
        let (_, store) = store();
        assert_eq!(store.get("nope"), None);
    }

    #[test]
    fn set_then_get() {
        let (_, mut store) = store();
        store.set("k", b"v".to_vec());
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn set_without_ttl_never_expires() {
        let (clock, mut store) = store();
        store.set("k", b"v".to_vec());
        clock.advance_millis(u64::MAX / 2);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn empty_key_and_value_are_allowed() {
        let (_, mut store) = store();
        store.set("", Vec::new());
        assert_eq!(store.get(""), Some(Vec::new()));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn ttl_expires_exactly_at_deadline() {
        let (clock, mut store) = store();
        clock.advance_millis(100);
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(50));

        clock.advance_millis(49);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
        assert_eq!(store.len(), 1);

        clock.advance_millis(1);
        assert_eq!(store.get("k"), None);
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn zero_ttl_is_immediately_expired() {
        let (_, mut store) = store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::ZERO);
        assert_eq!(store.get("k"), None);
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn sub_millisecond_ttl_rounds_up() {
        let (clock, mut store) = store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_micros(1));
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
        clock.advance_millis(1);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn huge_ttl_does_not_overflow() {
        let (clock, mut store) = store();
        clock.advance_millis(1_000);
        store.set_with_ttl("k", b"v".to_vec(), Duration::MAX);
        clock.advance_millis(u64::MAX / 2);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn set_replaces_ttl_with_no_expiry() {
        let (clock, mut store) = store();
        store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        store.set("k", b"new".to_vec());
        clock.advance_millis(1_000);
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn set_with_ttl_replaces_no_expiry() {
        let (clock, mut store) = store();
        store.set("k", b"old".to_vec());
        store.set_with_ttl("k", b"new".to_vec(), Duration::from_millis(10));
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
        clock.advance_millis(10);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn set_with_ttl_restarts_ttl_from_now() {
        let (clock, mut store) = store();
        store.set_with_ttl("k", b"v1".to_vec(), Duration::from_millis(10));
        clock.advance_millis(8);
        store.set_with_ttl("k", b"v2".to_vec(), Duration::from_millis(10));
        clock.advance_millis(8);
        assert_eq!(store.get("k"), Some(b"v2".to_vec()));
        clock.advance_millis(2);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn set_revives_expired_key() {
        let (clock, mut store) = store();
        store.set_with_ttl("k", b"v1".to_vec(), Duration::from_millis(1));
        clock.advance_millis(5);
        store.set("k", b"v2".to_vec());
        assert_eq!(store.get("k"), Some(b"v2".to_vec()));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn delete_live_returns_true() {
        let (_, mut store) = store();
        store.set("k", b"v".to_vec());
        assert!(store.delete("k"));
        assert_eq!(store.get("k"), None);
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn delete_missing_returns_false() {
        let (_, mut store) = store();
        assert!(!store.delete("k"));
    }

    #[test]
    fn delete_twice_returns_false_second_time() {
        let (_, mut store) = store();
        store.set("k", b"v".to_vec());
        assert!(store.delete("k"));
        assert!(!store.delete("k"));
    }

    #[test]
    fn delete_expired_returns_false_and_removes_entry() {
        let (clock, mut store) = store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(1));
        clock.advance_millis(1);
        assert!(!store.delete("k"));
        assert!(store.entries.is_empty());
    }

    #[test]
    fn len_counts_only_live_keys() {
        let (clock, mut store) = store();
        store.set("forever", b"1".to_vec());
        store.set_with_ttl("short", b"2".to_vec(), Duration::from_millis(5));
        store.set_with_ttl("long", b"3".to_vec(), Duration::from_millis(50));
        assert_eq!(store.len(), 3);
        assert!(!store.is_empty());

        clock.advance_millis(5);
        assert_eq!(store.len(), 2);

        clock.advance_millis(45);
        assert_eq!(store.len(), 1);

        store.delete("forever");
        assert_eq!(store.len(), 0);
        assert!(store.is_empty());
    }

    #[test]
    fn overwriting_does_not_double_count() {
        let (_, mut store) = store();
        store.set("k", b"1".to_vec());
        store.set("k", b"2".to_vec());
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn purge_expired_drops_only_expired_entries() {
        let (clock, mut store) = store();
        store.set("forever", b"1".to_vec());
        store.set_with_ttl("short", b"2".to_vec(), Duration::from_millis(5));
        store.set_with_ttl("long", b"3".to_vec(), Duration::from_millis(50));
        clock.advance_millis(5);

        store.purge_expired();
        assert_eq!(store.entries.len(), 2);
        assert_eq!(store.get("forever"), Some(b"1".to_vec()));
        assert_eq!(store.get("long"), Some(b"3".to_vec()));
    }

    #[test]
    fn accepts_owned_and_borrowed_keys_and_values() {
        let (_, mut store) = store();
        store.set(String::from("owned"), *b"array");
        store.set("borrowed", &b"slice"[..]);
        assert_eq!(store.get(String::from("owned")), Some(b"array".to_vec()));
        assert_eq!(store.get("borrowed"), Some(b"slice".to_vec()));
    }

    #[test]
    fn debug_does_not_leak_values() {
        let (_, mut store) = store();
        store.set("k", b"secret".to_vec());
        let debug = format!("{store:?}");
        assert!(!debug.contains("secret"));
        assert!(debug.contains("stored_entries: 1"));
    }

    #[test]
    fn store_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Store<SystemClock>>();
        assert_send_sync::<Store<ManualClock>>();
    }

    #[test]
    fn ttl_millis_ceil_rounds_and_saturates() {
        assert_eq!(ttl_millis_ceil(Duration::ZERO), 0);
        assert_eq!(ttl_millis_ceil(Duration::from_nanos(1)), 1);
        assert_eq!(ttl_millis_ceil(Duration::from_millis(7)), 7);
        assert_eq!(ttl_millis_ceil(Duration::from_micros(7_001)), 8);
        assert_eq!(ttl_millis_ceil(Duration::MAX), u64::MAX);
    }
}
