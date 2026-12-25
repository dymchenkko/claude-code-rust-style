//! The in-memory key-value store.

use std::collections::HashMap;
use std::fmt;
use std::time::Duration;

use crate::clock::Clock;

mod batch;
mod persist;

pub use batch::{Batch, BatchError};
pub use persist::PersistError;

/// A stored value together with its optional expiry time.
struct Entry {
    value: Vec<u8>,
    /// Clock time (in milliseconds) at which the value expires; `None` means never.
    expires_at: Option<u64>,
}

impl Entry {
    fn is_live(&self, now: u64) -> bool {
        self.expires_at.is_none_or(|at| now < at)
    }
}

/// An in-memory key-value store with optional per-key expiry.
///
/// Keys are strings and values are byte vectors. A value set with
/// [`set_with_ttl`](Self::set_with_ttl) expires once the clock reaches the
/// time it was set plus the TTL; from then on it behaves exactly as if it
/// were absent.
///
/// Expired entries are not removed eagerly: they keep occupying memory until
/// the key is set again or deleted.
///
/// Several changes can be applied atomically with [`apply`](Self::apply).
///
/// A store can be written to disk with [`save`](Self::save) and read back
/// with [`load`](Self::load); see those methods for the file format.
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
/// store.set_with_ttl("token", b"secret".to_vec(), Duration::from_millis(100));
/// assert_eq!(store.get("token"), Some(b"secret".to_vec()));
///
/// clock.advance_millis(100);
/// assert_eq!(store.get("token"), None);
/// assert!(!store.delete("token"));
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
    /// Replaces any existing value for `key`, including its expiry.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.insert(key.into(), value.into(), None);
    }

    /// Stores `value` under `key`, expiring `ttl` after now.
    ///
    /// Replaces any existing value for `key`, including its expiry. The clock
    /// has millisecond resolution, so `ttl` is rounded up to the next whole
    /// millisecond; a zero `ttl` stores a value that is already expired.
    /// TTLs too large to represent are treated as never expiring in practice
    /// (the expiry saturates at the clock's maximum value).
    pub fn set_with_ttl(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>, ttl: Duration) {
        let expires_at = self.clock.now_millis().saturating_add(ceil_millis(ttl));
        self.insert(key.into(), value.into(), Some(expires_at));
    }

    /// Returns a copy of the value for `key`, or `None` if it is missing or expired.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let now = self.clock.now_millis();
        self.entries.get(key).filter(|e| e.is_live(now)).map(|e| e.value.clone())
    }

    /// Removes `key`, returning whether a live (unexpired) value was removed.
    ///
    /// An expired entry for `key` is also discarded, but `false` is returned.
    pub fn delete(&mut self, key: &str) -> bool {
        let now = self.clock.now_millis();
        self.entries.remove(key).is_some_and(|e| e.is_live(now))
    }

    /// Returns the number of live (unexpired) keys.
    ///
    /// This scans all entries, so it runs in time linear in the number of
    /// stored entries, including expired ones not yet removed.
    #[must_use]
    pub fn len(&self) -> usize {
        let now = self.clock.now_millis();
        self.entries.values().filter(|e| e.is_live(now)).count()
    }

    /// Returns `true` if the store holds no live keys.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        let now = self.clock.now_millis();
        !self.entries.values().any(|e| e.is_live(now))
    }

    fn insert(&mut self, key: String, value: Vec<u8>, expires_at: Option<u64>) {
        self.entries.insert(key, Entry { value, expires_at });
    }
}

impl<C> fmt::Debug for Store<C> {
    // Values may be sensitive, and clocks need not implement `Debug`, so only
    // the entry count is shown.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store").field("entries", &self.entries.len()).finish_non_exhaustive()
    }
}

/// Converts `d` to whole milliseconds, rounding up and saturating at `u64::MAX`.
fn ceil_millis(d: Duration) -> u64 {
    let millis = d.as_millis() + u128::from(!d.subsec_nanos().is_multiple_of(1_000_000));
    u64::try_from(millis).unwrap_or(u64::MAX)
}
