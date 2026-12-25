//! The in-memory key-value store.

use std::collections::HashMap;
use std::time::Duration;

use crate::clock::Clock;

#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub(crate) value: Vec<u8>,
    /// Clock time (ms) at which the entry stops being live; `None` = never.
    pub(crate) expires_at: Option<u64>,
}

impl Entry {
    pub(crate) fn is_live(&self, now: u64) -> bool {
        self.expires_at.is_none_or(|t| now < t)
    }
}

/// A key-value store with optional per-key expiry.
///
/// Expired entries are invisible to every read. They are physically removed
/// when overwritten or deleted, or in bulk by [`Store::purge_expired`].
#[derive(Debug)]
pub struct Store<C: Clock> {
    pub(crate) clock: C,
    pub(crate) entries: HashMap<String, Entry>,
}

impl<C: Clock> Store<C> {
    /// Creates an empty store that reads time from `clock`.
    pub fn new(clock: C) -> Self {
        Self {
            clock,
            entries: HashMap::new(),
        }
    }

    /// Stores `value` under `key` with no expiry, replacing any previous
    /// value and expiry.
    pub fn set(&mut self, key: impl Into<String>, value: Vec<u8>) {
        self.entries.insert(
            key.into(),
            Entry {
                value,
                expires_at: None,
            },
        );
    }

    /// Stores `value` under `key`, expiring `ttl` after now. Replaces any
    /// previous value and expiry.
    ///
    /// The clock has millisecond resolution, so a sub-millisecond `ttl` is
    /// rounded up to 1 ms; only `Duration::ZERO` expires immediately.
    pub fn set_with_ttl(&mut self, key: impl Into<String>, value: Vec<u8>, ttl: Duration) {
        let expires_at = self.clock.now_millis().saturating_add(ttl_millis(ttl));
        self.entries.insert(
            key.into(),
            Entry {
                value,
                expires_at: Some(expires_at),
            },
        );
    }

    /// Returns a copy of the value for `key`, or `None` if it is missing or
    /// expired.
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let now = self.clock.now_millis();
        self.entries
            .get(key)
            .filter(|e| e.is_live(now))
            .map(|e| e.value.clone())
    }

    /// Removes `key`. Returns `true` only if a live value was removed; an
    /// expired entry is still cleaned up but reports `false`.
    pub fn delete(&mut self, key: &str) -> bool {
        let now = self.clock.now_millis();
        self.entries.remove(key).is_some_and(|e| e.is_live(now))
    }

    /// Number of live (unexpired) keys. Runs in O(n) over stored entries.
    pub fn len(&self) -> usize {
        let now = self.clock.now_millis();
        self.entries.values().filter(|e| e.is_live(now)).count()
    }

    /// Returns `true` if there are no live keys.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Drops all expired entries to reclaim memory. Returns how many were
    /// removed. Never changes what reads observe.
    pub fn purge_expired(&mut self) -> usize {
        let now = self.clock.now_millis();
        let before = self.entries.len();
        self.entries.retain(|_, e| e.is_live(now));
        before - self.entries.len()
    }
}

/// Converts a TTL to whole milliseconds, rounding up and saturating.
fn ttl_millis(ttl: Duration) -> u64 {
    let ms = ttl.as_millis() + u128::from(!ttl.subsec_nanos().is_multiple_of(1_000_000));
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

    const SEC: Duration = Duration::from_secs(1);

    #[test]
    fn set_get_roundtrip() {
        let (mut s, _) = store();
        assert_eq!(s.get("a"), None);
        s.set("a", b"1".to_vec());
        s.set(String::from("b"), vec![]);
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.get("b"), Some(vec![]));
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn set_never_expires() {
        let (mut s, c) = store();
        s.set("a", b"1".to_vec());
        c.advance_millis(u64::MAX / 2);
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
    }

    #[test]
    fn ttl_expires_at_exact_boundary() {
        let (mut s, c) = store();
        s.set_with_ttl("a", b"1".to_vec(), SEC);
        c.advance_millis(999);
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.len(), 1);
        c.advance_millis(1);
        assert_eq!(s.get("a"), None);
        assert_eq!(s.len(), 0);
        assert!(s.is_empty());
    }

    #[test]
    fn ttl_is_relative_to_set_time() {
        let (mut s, c) = store();
        c.advance_millis(5_000);
        s.set_with_ttl("a", b"1".to_vec(), SEC);
        c.advance_millis(999);
        assert!(s.get("a").is_some());
        c.advance_millis(1);
        assert!(s.get("a").is_none());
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
        assert!(s.get("a").is_some());
        c.advance_millis(1);
        assert!(s.get("a").is_none());

        s.set_with_ttl("b", b"1".to_vec(), Duration::from_micros(1500));
        c.advance_millis(1);
        assert!(s.get("b").is_some());
        c.advance_millis(1);
        assert!(s.get("b").is_none());
    }

    #[test]
    fn huge_ttl_saturates_instead_of_overflowing() {
        let (mut s, c) = store();
        c.advance_millis(10);
        s.set_with_ttl("a", b"1".to_vec(), Duration::MAX);
        c.advance_millis(u64::MAX / 2);
        assert!(s.get("a").is_some());
    }

    #[test]
    fn overwrite_replaces_value_and_expiry() {
        let (mut s, c) = store();
        // ttl -> no ttl
        s.set_with_ttl("a", b"1".to_vec(), SEC);
        s.set("a", b"2".to_vec());
        c.advance_millis(10_000);
        assert_eq!(s.get("a"), Some(b"2".to_vec()));

        // no ttl -> ttl
        s.set_with_ttl("a", b"3".to_vec(), SEC);
        assert_eq!(s.get("a"), Some(b"3".to_vec()));
        c.advance_millis(1_000);
        assert_eq!(s.get("a"), None);

        // ttl -> shorter/longer ttl
        s.set_with_ttl("b", b"1".to_vec(), SEC);
        s.set_with_ttl("b", b"2".to_vec(), 5 * SEC);
        c.advance_millis(1_000);
        assert_eq!(s.get("b"), Some(b"2".to_vec()));
        s.set_with_ttl("b", b"3".to_vec(), Duration::from_millis(10));
        c.advance_millis(10);
        assert_eq!(s.get("b"), None);
    }

    #[test]
    fn overwrite_revives_expired_key() {
        let (mut s, c) = store();
        s.set_with_ttl("a", b"1".to_vec(), SEC);
        c.advance_millis(2_000);
        assert_eq!(s.len(), 0);
        s.set("a", b"2".to_vec());
        assert_eq!(s.get("a"), Some(b"2".to_vec()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn delete_reports_live_removal_only() {
        let (mut s, c) = store();
        assert!(!s.delete("missing"));

        s.set("a", b"1".to_vec());
        assert!(s.delete("a"));
        assert!(!s.delete("a"));
        assert_eq!(s.get("a"), None);

        s.set_with_ttl("b", b"1".to_vec(), SEC);
        c.advance_millis(1_000);
        assert!(!s.delete("b"));
        assert_eq!(s.entries.len(), 0, "expired entry should still be dropped");
    }

    #[test]
    fn len_counts_only_live_keys() {
        let (mut s, c) = store();
        assert_eq!(s.len(), 0);
        s.set("forever", vec![1]);
        s.set_with_ttl("short", vec![2], SEC);
        s.set_with_ttl("long", vec![3], 3 * SEC);
        s.set("a", vec![4]);
        s.set("a", vec![5]); // overwrite doesn't double count
        assert_eq!(s.len(), 4);
        c.advance_millis(1_000);
        assert_eq!(s.len(), 3);
        c.advance_millis(2_000);
        assert_eq!(s.len(), 2);
        s.delete("a");
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn purge_expired_reclaims_only_dead_entries() {
        let (mut s, c) = store();
        s.set("keep", vec![1]);
        s.set_with_ttl("live", vec![2], 5 * SEC);
        s.set_with_ttl("dead1", vec![3], SEC);
        s.set_with_ttl("dead2", vec![4], SEC);
        c.advance_millis(1_000);
        assert_eq!(s.purge_expired(), 2);
        assert_eq!(s.entries.len(), 2);
        assert_eq!(s.len(), 2);
        assert_eq!(s.get("live"), Some(vec![2]));
        assert_eq!(s.purge_expired(), 0);
    }

    #[test]
    fn get_returns_independent_copy() {
        let (mut s, _) = store();
        s.set("a", b"1".to_vec());
        let mut v = s.get("a").unwrap();
        v.push(b'x');
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
    }

    #[test]
    fn ttl_millis_rounding() {
        assert_eq!(ttl_millis(Duration::ZERO), 0);
        assert_eq!(ttl_millis(Duration::from_nanos(1)), 1);
        assert_eq!(ttl_millis(Duration::from_millis(7)), 7);
        assert_eq!(ttl_millis(Duration::from_nanos(7_000_001)), 8);
        assert_eq!(ttl_millis(Duration::MAX), u64::MAX);
    }

    #[test]
    fn works_with_system_clock() {
        let mut s = Store::new(SystemClock);
        s.set("a", b"1".to_vec());
        s.set_with_ttl("b", b"2".to_vec(), Duration::from_secs(3600));
        s.set_with_ttl("c", b"3".to_vec(), Duration::ZERO);
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.get("b"), Some(b"2".to_vec()));
        assert_eq!(s.get("c"), None);
        assert_eq!(s.len(), 2);
    }
}
