//! An in-memory key-value store with optional per-key expiry.

use std::collections::HashMap;
use std::time::Duration;

use crate::clock::Clock;

mod batch;
mod persist;

pub use batch::{ApplyError, Batch};
pub use persist::{Corruption, LoadError};

/// A stored value and the time at which it stops being live.
#[derive(Debug, Clone)]
struct Entry {
    value: Vec<u8>,
    /// Clock time (in milliseconds) at which the entry expires, or `None` if
    /// it never expires. An entry is expired once `now >= expires_at`.
    expires_at: Option<u64>,
}

impl Entry {
    fn is_live(&self, now: u64) -> bool {
        self.expires_at.is_none_or(|expires_at| now < expires_at)
    }
}

/// An in-memory key-value store mapping string keys to byte values.
///
/// Values may be given a time-to-live, measured against the store's [`Clock`].
/// Expired values are never returned or counted, even though they may still
/// occupy memory until their key is overwritten or deleted.
///
/// A store can be written to disk with [`Store::save`] and read back with
/// [`Store::load`].
///
/// # Examples
///
/// ```
/// use std::time::Duration;
///
/// use kvlite::Store;
/// use kvlite::clock::ManualClock;
///
/// let clock = ManualClock::new();
/// let mut store = Store::new(clock.clone());
/// store.set_with_ttl("session", b"abc".to_vec(), Duration::from_secs(1));
/// assert_eq!(store.get("session"), Some(b"abc".to_vec()));
///
/// clock.advance_millis(1_000);
/// assert_eq!(store.get("session"), None);
/// ```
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
        self.entries.insert(
            key.into(),
            Entry {
                value,
                expires_at: None,
            },
        );
    }

    /// Stores `value` under `key`, expiring `ttl` from now, replacing any
    /// existing value and expiry.
    ///
    /// The clock has millisecond resolution, so `ttl` is rounded up to the next
    /// whole millisecond. A zero `ttl` stores a value that is already expired.
    pub fn set_with_ttl(&mut self, key: impl Into<String>, value: Vec<u8>, ttl: Duration) {
        let expires_at = self.clock.now_millis().saturating_add(ttl_to_millis(ttl));
        self.entries.insert(
            key.into(),
            Entry {
                value,
                expires_at: Some(expires_at),
            },
        );
    }

    /// Returns a copy of the value stored under `key`, or `None` if the key is
    /// missing or its value has expired.
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let now = self.clock.now_millis();
        self.entries
            .get(key)
            .filter(|entry| entry.is_live(now))
            .map(|entry| entry.value.clone())
    }

    /// Removes the value stored under `key`.
    ///
    /// Returns `true` if a live value was removed, and `false` if the key was
    /// missing or its value had already expired.
    pub fn delete(&mut self, key: &str) -> bool {
        let now = self.clock.now_millis();
        self.entries
            .remove(key)
            .is_some_and(|entry| entry.is_live(now))
    }

    /// Returns the number of keys with live (unexpired) values.
    ///
    /// This takes time proportional to the number of stored entries, including
    /// expired ones that have not yet been removed.
    pub fn len(&self) -> usize {
        let now = self.clock.now_millis();
        self.entries
            .values()
            .filter(|entry| entry.is_live(now))
            .count()
    }

    /// Returns `true` if the store holds no live values.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Converts `ttl` to whole milliseconds, rounding up and saturating at
/// `u64::MAX`.
fn ttl_to_millis(ttl: Duration) -> u64 {
    let millis = ttl.as_nanos().div_ceil(1_000_000);
    u64::try_from(millis).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{ManualClock, SystemClock};

    fn new_store() -> (ManualClock, Store<ManualClock>) {
        let clock = ManualClock::new();
        let store = Store::new(clock.clone());
        (clock, store)
    }

    #[test]
    fn get_missing_key_returns_none() {
        let (_, store) = new_store();
        assert_eq!(store.get("missing"), None);
    }

    #[test]
    fn set_then_get_returns_value() {
        let (_, mut store) = new_store();
        store.set("k", b"v".to_vec());
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn set_accepts_owned_and_borrowed_keys() {
        let (_, mut store) = new_store();
        store.set(String::from("owned"), b"1".to_vec());
        store.set("borrowed", b"2".to_vec());
        assert_eq!(store.get("owned"), Some(b"1".to_vec()));
        assert_eq!(store.get("borrowed"), Some(b"2".to_vec()));
    }

    #[test]
    fn empty_key_and_value_are_stored() {
        let (_, mut store) = new_store();
        store.set("", Vec::new());
        assert_eq!(store.get(""), Some(Vec::new()));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn set_without_ttl_never_expires() {
        let (clock, mut store) = new_store();
        store.set("k", b"v".to_vec());
        clock.advance_millis(u64::MAX / 2);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn ttl_value_is_live_until_deadline() {
        let (clock, mut store) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(100));
        clock.advance_millis(99);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
        clock.advance_millis(1);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn ttl_is_measured_from_time_of_set() {
        let (clock, mut store) = new_store();
        clock.advance_millis(1_000);
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(100));
        clock.advance_millis(99);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
        clock.advance_millis(1);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn zero_ttl_is_immediately_expired() {
        let (_, mut store) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::ZERO);
        assert_eq!(store.get("k"), None);
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn sub_millisecond_ttl_rounds_up() {
        let (clock, mut store) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_micros(1));
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
        clock.advance_millis(1);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn huge_ttl_saturates_instead_of_overflowing() {
        let (clock, mut store) = new_store();
        clock.advance_millis(1_000);
        store.set_with_ttl("k", b"v".to_vec(), Duration::MAX);
        clock.advance_millis(u64::MAX / 2);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn set_replaces_value() {
        let (_, mut store) = new_store();
        store.set("k", b"old".to_vec());
        store.set("k", b"new".to_vec());
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn set_clears_previous_ttl() {
        let (clock, mut store) = new_store();
        store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        store.set("k", b"new".to_vec());
        clock.advance_millis(1_000);
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn set_with_ttl_adds_expiry_to_permanent_key() {
        let (clock, mut store) = new_store();
        store.set("k", b"old".to_vec());
        store.set_with_ttl("k", b"new".to_vec(), Duration::from_millis(10));
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
        clock.advance_millis(10);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn set_with_ttl_replaces_previous_ttl() {
        let (clock, mut store) = new_store();
        store.set_with_ttl("k", b"v1".to_vec(), Duration::from_millis(10));
        clock.advance_millis(5);
        store.set_with_ttl("k", b"v2".to_vec(), Duration::from_millis(10));
        clock.advance_millis(9);
        assert_eq!(store.get("k"), Some(b"v2".to_vec()));
        clock.advance_millis(1);
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn set_revives_expired_key() {
        let (clock, mut store) = new_store();
        store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        store.set("k", b"new".to_vec());
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn delete_live_key_returns_true_and_removes_it() {
        let (_, mut store) = new_store();
        store.set("k", b"v".to_vec());
        assert!(store.delete("k"));
        assert_eq!(store.get("k"), None);
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn delete_missing_key_returns_false() {
        let (_, mut store) = new_store();
        assert!(!store.delete("missing"));
    }

    #[test]
    fn delete_twice_returns_false_second_time() {
        let (_, mut store) = new_store();
        store.set("k", b"v".to_vec());
        assert!(store.delete("k"));
        assert!(!store.delete("k"));
    }

    #[test]
    fn delete_expired_key_returns_false() {
        let (clock, mut store) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        assert!(!store.delete("k"));
    }

    #[test]
    fn delete_unexpired_ttl_key_returns_true() {
        let (clock, mut store) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        clock.advance_millis(9);
        assert!(store.delete("k"));
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn len_counts_only_live_keys() {
        let (clock, mut store) = new_store();
        assert_eq!(store.len(), 0);
        assert!(store.is_empty());

        store.set("permanent", b"p".to_vec());
        store.set_with_ttl("short", b"s".to_vec(), Duration::from_millis(10));
        store.set_with_ttl("long", b"l".to_vec(), Duration::from_millis(20));
        assert_eq!(store.len(), 3);

        clock.advance_millis(10);
        assert_eq!(store.len(), 2);

        clock.advance_millis(10);
        assert_eq!(store.len(), 1);
        assert!(!store.is_empty());

        store.delete("permanent");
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
    fn ttl_to_millis_rounds_up_and_saturates() {
        assert_eq!(ttl_to_millis(Duration::ZERO), 0);
        assert_eq!(ttl_to_millis(Duration::from_nanos(1)), 1);
        assert_eq!(ttl_to_millis(Duration::from_millis(5)), 5);
        assert_eq!(ttl_to_millis(Duration::from_nanos(5_000_001)), 6);
        assert_eq!(ttl_to_millis(Duration::MAX), u64::MAX);
    }
}
