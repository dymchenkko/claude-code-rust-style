//! The in-memory key-value store.

use std::collections::HashMap;
use std::fmt;
use std::time::Duration;

use crate::clock::Clock;

/// A stored value and the instant (in clock milliseconds) at which it expires.
pub(crate) struct Entry {
    pub(crate) value: Vec<u8>,
    /// `None` means the entry never expires.
    pub(crate) expires_at: Option<u64>,
}

impl Entry {
    /// An entry is live strictly before its expiry instant.
    pub(crate) fn is_live(&self, now: u64) -> bool {
        self.expires_at.is_none_or(|at| now < at)
    }
}

/// An in-memory key-value store with optional per-key expiry.
///
/// Keys are strings and values are byte vectors. Entries written with
/// [`set_with_ttl`](Self::set_with_ttl) stop being visible once the clock
/// reaches the time they were set plus their TTL.
///
/// Expired entries are invisible to every read but are only reclaimed from
/// memory when overwritten, deleted, or swept by
/// [`remove_expired`](Self::remove_expired).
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
    pub(crate) clock: C,
    pub(crate) entries: HashMap<String, Entry>,
}

impl<C: Clock> Store<C> {
    /// Creates an empty store that reads time from `clock`.
    #[must_use]
    pub fn new(clock: C) -> Self {
        Self {
            clock,
            entries: HashMap::new(),
        }
    }

    /// Stores `value` under `key` with no expiry.
    ///
    /// Any existing value for `key` is replaced, including its expiry.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.insert(key.into(), value.into(), None);
    }

    /// Stores `value` under `key`, expiring `ttl` after now.
    ///
    /// Any existing value for `key` is replaced, including its expiry.
    ///
    /// The clock has millisecond resolution, so a `ttl` with a sub-millisecond
    /// part is rounded up: a value never expires earlier than requested. A
    /// zero `ttl` stores a value that is already expired. A `ttl` too large to
    /// represent is clamped, which in practice means it never expires.
    pub fn set_with_ttl(
        &mut self,
        key: impl Into<String>,
        value: impl Into<Vec<u8>>,
        ttl: Duration,
    ) {
        let expires_at = self.clock.now_millis().saturating_add(ttl_millis_ceil(ttl));
        self.insert(key.into(), value.into(), Some(expires_at));
    }

    /// Returns a copy of the value for `key`, or `None` if it is missing or expired.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let now = self.clock.now_millis();
        self.entries
            .get(key)
            .filter(|e| e.is_live(now))
            .map(|e| e.value.clone())
    }

    /// Removes `key`, returning `true` if a live value was removed.
    ///
    /// An expired entry is also removed, but `false` is returned because it
    /// was already invisible.
    pub fn delete(&mut self, key: &str) -> bool {
        let now = self.clock.now_millis();
        self.entries.remove(key).is_some_and(|e| e.is_live(now))
    }

    /// Returns the number of live (unexpired) keys.
    ///
    /// This scans every entry, so it is `O(n)` in the number of stored
    /// entries, including expired ones not yet reclaimed.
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

    /// Frees memory held by expired entries, returning how many were removed.
    ///
    /// Expired entries are never visible, so this has no observable effect
    /// other than reducing memory use. Long-running embedders that use TTLs
    /// should call it periodically.
    pub fn remove_expired(&mut self) -> usize {
        let now = self.clock.now_millis();
        let before = self.entries.len();
        self.entries.retain(|_, e| e.is_live(now));
        before - self.entries.len()
    }

    fn insert(&mut self, key: String, value: Vec<u8>, expires_at: Option<u64>) {
        self.entries.insert(key, Entry { value, expires_at });
    }
}

impl<C> fmt::Debug for Store<C> {
    // Values may be sensitive, and `C` need not be `Debug`, so only the size is shown.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store")
            .field("stored_entries", &self.entries.len())
            .finish_non_exhaustive()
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
        let (_, s) = store();
        assert_eq!(s.get("nope"), None);
    }

    #[test]
    fn set_then_get() {
        let (clock, mut s) = store();
        s.set("k", b"v".to_vec());
        clock.advance_millis(u64::MAX / 2);
        assert_eq!(s.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn empty_key_and_value_are_allowed() {
        let (_, mut s) = store();
        s.set("", Vec::new());
        assert_eq!(s.get(""), Some(Vec::new()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn ttl_expires_exactly_at_deadline() {
        let (clock, mut s) = store();
        s.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(100));
        clock.advance_millis(99);
        assert_eq!(s.get("k"), Some(b"v".to_vec()));
        clock.advance_millis(1);
        assert_eq!(s.get("k"), None);
    }

    #[test]
    fn ttl_is_relative_to_set_time() {
        let (clock, mut s) = store();
        clock.advance_millis(1_000);
        s.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        clock.advance_millis(9);
        assert!(s.get("k").is_some());
        clock.advance_millis(1);
        assert!(s.get("k").is_none());
    }

    #[test]
    fn zero_ttl_is_immediately_expired() {
        let (_, mut s) = store();
        s.set_with_ttl("k", b"v".to_vec(), Duration::ZERO);
        assert_eq!(s.get("k"), None);
        assert_eq!(s.len(), 0);
    }

    #[test]
    fn sub_millisecond_ttl_rounds_up() {
        let (clock, mut s) = store();
        s.set_with_ttl("k", b"v".to_vec(), Duration::from_micros(1));
        assert!(s.get("k").is_some());
        clock.advance_millis(1);
        assert!(s.get("k").is_none());

        s.set_with_ttl("k", b"v".to_vec(), Duration::from_micros(1_500));
        clock.advance_millis(1);
        assert!(s.get("k").is_some());
        clock.advance_millis(1);
        assert!(s.get("k").is_none());
    }

    #[test]
    fn huge_ttl_does_not_overflow() {
        let (clock, mut s) = store();
        clock.advance_millis(10);
        s.set_with_ttl("k", b"v".to_vec(), Duration::MAX);
        clock.advance_millis(u64::MAX / 2);
        assert!(s.get("k").is_some());
    }

    #[test]
    fn set_replaces_ttl_with_no_expiry() {
        let (clock, mut s) = store();
        s.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        s.set("k", b"new".to_vec());
        clock.advance_millis(1_000);
        assert_eq!(s.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn set_with_ttl_replaces_no_expiry() {
        let (clock, mut s) = store();
        s.set("k", b"old".to_vec());
        s.set_with_ttl("k", b"new".to_vec(), Duration::from_millis(10));
        assert_eq!(s.get("k"), Some(b"new".to_vec()));
        clock.advance_millis(10);
        assert_eq!(s.get("k"), None);
    }

    #[test]
    fn set_with_ttl_replaces_previous_ttl() {
        let (clock, mut s) = store();
        s.set_with_ttl("k", b"a".to_vec(), Duration::from_millis(10));
        clock.advance_millis(5);
        s.set_with_ttl("k", b"b".to_vec(), Duration::from_millis(10));
        clock.advance_millis(9);
        assert_eq!(s.get("k"), Some(b"b".to_vec()));
        clock.advance_millis(1);
        assert_eq!(s.get("k"), None);

        // A shorter TTL also replaces a longer one.
        s.set_with_ttl("k", b"c".to_vec(), Duration::from_secs(60));
        s.set_with_ttl("k", b"d".to_vec(), Duration::from_millis(1));
        clock.advance_millis(1);
        assert_eq!(s.get("k"), None);
    }

    #[test]
    fn set_revives_expired_key() {
        let (clock, mut s) = store();
        s.set_with_ttl("k", b"a".to_vec(), Duration::from_millis(1));
        clock.advance_millis(1);
        assert_eq!(s.get("k"), None);
        s.set("k", b"b".to_vec());
        assert_eq!(s.get("k"), Some(b"b".to_vec()));
    }

    #[test]
    fn delete_live_returns_true() {
        let (_, mut s) = store();
        s.set("k", b"v".to_vec());
        assert!(s.delete("k"));
        assert_eq!(s.get("k"), None);
        assert!(!s.delete("k"));
    }

    #[test]
    fn delete_missing_returns_false() {
        let (_, mut s) = store();
        assert!(!s.delete("k"));
    }

    #[test]
    fn delete_expired_returns_false_and_frees_entry() {
        let (clock, mut s) = store();
        s.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(1));
        clock.advance_millis(1);
        assert!(!s.delete("k"));
        assert_eq!(s.entries.len(), 0);
    }

    #[test]
    fn len_counts_only_live_keys() {
        let (clock, mut s) = store();
        assert_eq!(s.len(), 0);
        assert!(s.is_empty());
        s.set("forever", b"1".to_vec());
        s.set_with_ttl("short", b"2".to_vec(), Duration::from_millis(5));
        s.set_with_ttl("long", b"3".to_vec(), Duration::from_millis(50));
        assert_eq!(s.len(), 3);
        clock.advance_millis(5);
        assert_eq!(s.len(), 2);
        clock.advance_millis(45);
        assert_eq!(s.len(), 1);
        assert!(!s.is_empty());
        s.delete("forever");
        assert!(s.is_empty());
    }

    #[test]
    fn len_does_not_double_count_overwrites() {
        let (_, mut s) = store();
        s.set("k", b"1".to_vec());
        s.set("k", b"2".to_vec());
        s.set_with_ttl("k", b"3".to_vec(), Duration::from_secs(1));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn remove_expired_frees_only_expired() {
        let (clock, mut s) = store();
        s.set("a", b"1".to_vec());
        s.set_with_ttl("b", b"2".to_vec(), Duration::from_millis(1));
        s.set_with_ttl("c", b"3".to_vec(), Duration::from_millis(10));
        clock.advance_millis(1);
        assert_eq!(s.remove_expired(), 1);
        assert_eq!(s.entries.len(), 2);
        assert_eq!(s.len(), 2);
        assert_eq!(s.remove_expired(), 0);
    }

    #[test]
    fn debug_does_not_leak_values() {
        let (_, mut s) = store();
        s.set("secret-key", b"secret-value".to_vec());
        let out = format!("{s:?}");
        assert!(!out.contains("secret"), "{out}");
    }

    #[test]
    fn store_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Store<ManualClock>>();
        assert_send_sync::<Store<crate::clock::SystemClock>>();
    }
}
