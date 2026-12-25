//! The in-memory key-value store.

use std::collections::HashMap;
use std::time::Duration;

use crate::clock::Clock;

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
}
