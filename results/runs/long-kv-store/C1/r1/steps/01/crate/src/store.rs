//! In-memory key-value storage with optional per-key expiry.

use std::collections::HashMap;
use std::time::Duration;

use crate::clock::Clock;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{ManualClock, SystemClock};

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
}
