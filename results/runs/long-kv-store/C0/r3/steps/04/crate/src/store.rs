//! In-memory key-value store with optional per-key expiry.

use std::collections::HashMap;
use std::time::Duration;

use crate::clock::Clock;

mod batch;
mod persist;
mod shared;

pub use batch::{Batch, BatchError};
pub use persist::LoadError;
pub use shared::SharedStore;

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

/// An in-memory key-value store whose entries may expire.
///
/// Expired entries are invisible to all read operations. They are removed
/// lazily: when their key is overwritten or deleted, and by an amortized sweep
/// that runs as the store grows, so memory stays proportional to the number of
/// live keys even if expired keys are never touched again.
#[derive(Debug)]
pub struct Store<C: Clock> {
    clock: C,
    entries: HashMap<String, Entry>,
    /// Entry count at which the next expiry sweep runs.
    sweep_at: usize,
}

const MIN_SWEEP_AT: usize = 64;

impl<C: Clock> Store<C> {
    /// Creates an empty store using `clock` as its time source.
    pub fn new(clock: C) -> Self {
        Self {
            clock,
            entries: HashMap::new(),
            sweep_at: MIN_SWEEP_AT,
        }
    }

    /// Stores `value` under `key` with no expiry, replacing any existing value and expiry.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.insert(key.into(), value.into(), None);
    }

    /// Stores `value` under `key`, expiring `ttl` from now. Replaces any
    /// existing value and expiry. A zero `ttl` stores an already-expired entry.
    ///
    /// The clock has millisecond resolution; sub-millisecond parts of `ttl`
    /// round up so a nonzero TTL never expires early.
    pub fn set_with_ttl(
        &mut self,
        key: impl Into<String>,
        value: impl Into<Vec<u8>>,
        ttl: Duration,
    ) {
        let now = self.clock.now_millis();
        let expires_at = now.saturating_add(ttl_millis(ttl));
        self.insert(key.into(), value.into(), Some(expires_at));
    }

    /// Returns a copy of the value for `key`, or `None` if it is missing or expired.
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let now = self.clock.now_millis();
        self.entries
            .get(key)
            .filter(|e| e.is_live(now))
            .map(|e| e.value.clone())
    }

    /// Removes `key`. Returns `true` if a live (unexpired) value was removed.
    pub fn delete(&mut self, key: &str) -> bool {
        let now = self.clock.now_millis();
        self.entries.remove(key).is_some_and(|e| e.is_live(now))
    }

    /// Returns the number of live (unexpired) keys. Runs in O(n) over stored entries.
    pub fn len(&self) -> usize {
        let now = self.clock.now_millis();
        self.entries.values().filter(|e| e.is_live(now)).count()
    }

    /// Returns `true` if there are no live keys.
    pub fn is_empty(&self) -> bool {
        let now = self.clock.now_millis();
        !self.entries.values().any(|e| e.is_live(now))
    }

    fn insert(&mut self, key: String, value: Vec<u8>, expires_at: Option<u64>) {
        self.entries.insert(key, Entry { value, expires_at });
        if self.entries.len() >= self.sweep_at {
            self.sweep();
        }
    }

    /// Drops expired entries, then schedules the next sweep at twice the
    /// remaining size so total sweep cost is amortized O(1) per insert.
    fn sweep(&mut self) {
        let now = self.clock.now_millis();
        self.entries.retain(|_, e| e.is_live(now));
        self.sweep_at = (self.entries.len() * 2).max(MIN_SWEEP_AT);
    }
}

/// Converts `ttl` to whole milliseconds, rounding up and saturating at `u64::MAX`.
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
    fn get_missing_is_none() {
        let (s, _) = store();
        assert_eq!(s.get("nope"), None);
        assert_eq!(s.len(), 0);
        assert!(s.is_empty());
    }

    #[test]
    fn set_and_get() {
        let (mut s, clock) = store();
        s.set("a", b"1".to_vec());
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        clock.advance_millis(u64::MAX / 2);
        assert_eq!(
            s.get("a"),
            Some(b"1".to_vec()),
            "no-ttl values never expire"
        );
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn empty_key_and_value() {
        let (mut s, _) = store();
        s.set("", Vec::new());
        assert_eq!(s.get(""), Some(Vec::new()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn ttl_expires_exactly_at_deadline() {
        let (mut s, clock) = store();
        clock.advance_millis(1_000);
        s.set_with_ttl("a", b"v".to_vec(), Duration::from_millis(100));
        clock.advance_millis(99);
        assert_eq!(s.get("a"), Some(b"v".to_vec()));
        assert_eq!(s.len(), 1);
        clock.advance_millis(1);
        assert_eq!(s.get("a"), None);
        assert_eq!(s.len(), 0);
    }

    #[test]
    fn zero_ttl_is_immediately_expired() {
        let (mut s, _) = store();
        s.set_with_ttl("a", b"v".to_vec(), Duration::ZERO);
        assert_eq!(s.get("a"), None);
        assert_eq!(s.len(), 0);
        assert!(!s.delete("a"));
    }

    #[test]
    fn sub_millisecond_ttl_rounds_up() {
        let (mut s, clock) = store();
        s.set_with_ttl("a", b"v".to_vec(), Duration::from_micros(1));
        assert_eq!(s.get("a"), Some(b"v".to_vec()));
        clock.advance_millis(1);
        assert_eq!(s.get("a"), None);
    }

    #[test]
    fn huge_ttl_saturates_instead_of_overflowing() {
        let (mut s, clock) = store();
        clock.advance_millis(10);
        s.set_with_ttl("a", b"v".to_vec(), Duration::MAX);
        clock.advance_millis(u64::MAX / 2);
        assert_eq!(s.get("a"), Some(b"v".to_vec()));
    }

    #[test]
    fn reset_replaces_value_and_clears_ttl() {
        let (mut s, clock) = store();
        s.set_with_ttl("a", b"old".to_vec(), Duration::from_millis(10));
        s.set("a", b"new".to_vec());
        clock.advance_millis(1_000);
        assert_eq!(s.get("a"), Some(b"new".to_vec()));
    }

    #[test]
    fn reset_adds_ttl_to_permanent_key() {
        let (mut s, clock) = store();
        s.set("a", b"old".to_vec());
        s.set_with_ttl("a", b"new".to_vec(), Duration::from_millis(10));
        assert_eq!(s.get("a"), Some(b"new".to_vec()));
        clock.advance_millis(10);
        assert_eq!(s.get("a"), None);
    }

    #[test]
    fn reset_ttl_restarts_from_new_set_time() {
        let (mut s, clock) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_millis(10));
        clock.advance_millis(8);
        s.set_with_ttl("a", b"2".to_vec(), Duration::from_millis(10));
        clock.advance_millis(8);
        assert_eq!(s.get("a"), Some(b"2".to_vec()));
        clock.advance_millis(2);
        assert_eq!(s.get("a"), None);
    }

    #[test]
    fn reset_can_shorten_ttl() {
        let (mut s, clock) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_secs(60));
        s.set_with_ttl("a", b"2".to_vec(), Duration::from_millis(5));
        clock.advance_millis(5);
        assert_eq!(s.get("a"), None);
    }

    #[test]
    fn expired_key_can_be_set_again() {
        let (mut s, clock) = store();
        s.set_with_ttl("a", b"1".to_vec(), Duration::from_millis(5));
        clock.advance_millis(5);
        assert_eq!(s.get("a"), None);
        s.set("a", b"2".to_vec());
        assert_eq!(s.get("a"), Some(b"2".to_vec()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn delete_reports_live_removal() {
        let (mut s, clock) = store();
        assert!(!s.delete("missing"));

        s.set("a", b"1".to_vec());
        assert!(s.delete("a"));
        assert_eq!(s.get("a"), None);
        assert!(!s.delete("a"), "second delete finds nothing");

        s.set_with_ttl("b", b"2".to_vec(), Duration::from_millis(5));
        clock.advance_millis(5);
        assert!(!s.delete("b"), "expired value is not live");
        assert_eq!(s.len(), 0);
    }

    #[test]
    fn len_counts_only_live_keys() {
        let (mut s, clock) = store();
        s.set("perm", b"p".to_vec());
        s.set_with_ttl("short", b"s".to_vec(), Duration::from_millis(10));
        s.set_with_ttl("long", b"l".to_vec(), Duration::from_millis(20));
        assert_eq!(s.len(), 3);
        clock.advance_millis(10);
        assert_eq!(s.len(), 2);
        clock.advance_millis(10);
        assert_eq!(s.len(), 1);
        assert!(!s.is_empty());
        s.delete("perm");
        assert!(s.is_empty());
    }

    #[test]
    fn overwriting_does_not_double_count() {
        let (mut s, _) = store();
        s.set("a", b"1".to_vec());
        s.set("a", b"2".to_vec());
        s.set_with_ttl("a", b"3".to_vec(), Duration::from_secs(1));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn expired_entries_are_swept_as_store_grows() {
        let (mut s, clock) = store();
        for i in 0..1_000 {
            s.set_with_ttl(format!("k{i}"), b"v".to_vec(), Duration::from_millis(1));
            clock.advance_millis(1);
        }
        assert_eq!(s.len(), 0);
        assert!(
            s.entries.len() < 2 * MIN_SWEEP_AT,
            "stored {} entries",
            s.entries.len()
        );
    }

    #[test]
    fn sweep_keeps_live_entries() {
        let (mut s, clock) = store();
        for i in 0..500 {
            s.set(format!("p{i}"), vec![i as u8]);
            s.set_with_ttl(format!("t{i}"), b"v".to_vec(), Duration::from_millis(1));
            clock.advance_millis(1);
        }
        assert_eq!(s.len(), 500);
        for i in 0..500 {
            assert_eq!(s.get(&format!("p{i}")), Some(vec![i as u8]));
        }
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
}
