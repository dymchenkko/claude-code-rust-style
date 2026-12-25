//! The in-memory key-value [`Store`].

use std::collections::HashMap;
use std::time::Duration;

use crate::clock::Clock;

/// One stored value and the time it stops being visible.
#[derive(Debug, Clone)]
struct Entry {
    value: Vec<u8>,
    /// Clock time in milliseconds at which the entry expires, or `None` if it never does.
    expires_at: Option<u64>,
}

impl Entry {
    fn is_live(&self, now: u64) -> bool {
        self.expires_at.is_none_or(|deadline| now < deadline)
    }
}

/// An in-memory map from string keys to byte values, with optional per-key expiry.
///
/// Expiry is measured with the [`Clock`] passed to [`Store::new`]. An entry set with a
/// time-to-live of `ttl` at clock time `t` is visible while the clock reads less than
/// `t + ttl` and expired from then on. Expiry has millisecond resolution; sub-millisecond
/// parts of a `ttl` are truncated, so a `ttl` below one millisecond expires immediately.
///
/// Expired entries are invisible to every method, but they keep occupying memory until
/// the key is overwritten with [`set`](Store::set) / [`set_with_ttl`](Store::set_with_ttl)
/// or removed with [`delete`](Store::delete).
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
///
/// store.set("config", b"v1");
/// store.set_with_ttl("session", b"token", Duration::from_secs(30));
/// assert_eq!(store.len(), 2);
///
/// clock.advance_millis(30_000);
/// assert_eq!(store.get("session"), None);
/// assert_eq!(store.get("config"), Some(b"v1".to_vec()));
/// assert_eq!(store.len(), 1);
/// ```
#[derive(Debug)]
pub struct Store<C> {
    clock: C,
    entries: HashMap<String, Entry>,
}

impl<C: Clock> Store<C> {
    /// Creates an empty store that measures expiry with `clock`.
    ///
    /// Use [`SystemClock`](crate::clock::SystemClock) in production and
    /// [`ManualClock`](crate::clock::ManualClock) to control time in tests.
    pub fn new(clock: C) -> Self {
        Self {
            clock,
            entries: HashMap::new(),
        }
    }

    /// Stores `value` under `key` with no expiry.
    ///
    /// Any previous value for `key` is replaced, and any previous expiry is cleared.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.insert(key.into(), value.into(), None);
    }

    /// Stores `value` under `key`, expiring `ttl` after now.
    ///
    /// Any previous value and expiry for `key` are replaced. A `ttl` so large that the
    /// deadline would overflow the clock's range is treated as never expiring.
    pub fn set_with_ttl(
        &mut self,
        key: impl Into<String>,
        value: impl Into<Vec<u8>>,
        ttl: Duration,
    ) {
        let ttl_millis = u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX);
        let expires_at = self.clock.now_millis().checked_add(ttl_millis);
        self.insert(key.into(), value.into(), expires_at);
    }

    /// Returns a copy of the value stored under `key`, or `None` if it is missing or expired.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let now = self.clock.now_millis();
        self.entries
            .get(key)
            .filter(|entry| entry.is_live(now))
            .map(|entry| entry.value.clone())
    }

    /// Removes `key`, returning whether a live (unexpired) value was removed.
    ///
    /// An expired entry for `key` is also discarded, but `false` is returned.
    pub fn delete(&mut self, key: &str) -> bool {
        let now = self.clock.now_millis();
        self.entries
            .remove(key)
            .is_some_and(|entry| entry.is_live(now))
    }

    /// Returns the number of live (unexpired) keys.
    ///
    /// This inspects every stored entry, so it runs in time linear in the number of
    /// entries, including expired ones not yet removed.
    #[must_use]
    pub fn len(&self) -> usize {
        let now = self.clock.now_millis();
        self.entries
            .values()
            .filter(|entry| entry.is_live(now))
            .count()
    }

    /// Returns `true` if the store holds no live keys.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        let now = self.clock.now_millis();
        !self.entries.values().any(|entry| entry.is_live(now))
    }

    fn insert(&mut self, key: String, value: Vec<u8>, expires_at: Option<u64>) {
        self.entries.insert(key, Entry { value, expires_at });
    }
}
