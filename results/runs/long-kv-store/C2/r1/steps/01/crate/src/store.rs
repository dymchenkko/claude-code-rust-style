//! The in-memory [`Store`].

use std::collections::HashMap;
use std::fmt;
use std::time::Duration;

use crate::clock::Clock;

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
}
