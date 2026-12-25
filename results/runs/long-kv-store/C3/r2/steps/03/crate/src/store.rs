//! The in-memory [`Store`] and its expiry rules.

use std::collections::HashMap;
use std::time::Duration;

use crate::clock::Clock;

mod batch;
mod persist;

pub use batch::{Batch, BatchError};
pub use persist::PersistError;

/// One stored value and the instant (in clock milliseconds) it stops being live.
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
/// Keys are strings and values are byte vectors. Each value is either
/// permanent ([`set`](Self::set)) or expires a fixed duration after it was
/// written ([`set_with_ttl`](Self::set_with_ttl)). Time is read from the
/// [`Clock`] passed to [`new`](Self::new), so tests can drive expiry
/// deterministically with a [`ManualClock`](crate::clock::ManualClock).
///
/// # Expiry semantics
///
/// A value written at time `t` with TTL `d` is live while the clock reads
/// strictly less than `t + d`, and expired from `t + d` onwards. The clock has
/// millisecond resolution, so sub-millisecond parts of a TTL are rounded *up*:
/// a value never expires earlier than requested. A zero TTL therefore stores a
/// value that is already expired. TTLs too large to represent saturate and
/// effectively never expire.
///
/// Expired values are invisible to every read operation. They are reclaimed
/// when their key is overwritten or deleted.
///
/// # Batches
///
/// [`apply`](Self::apply) applies a [`Batch`] of puts and removes
/// atomically: either every change takes effect, or none does.
///
/// # Persistence
///
/// [`save`](Self::save) writes live keys to a snapshot file and
/// [`load`](Self::load) restores them. TTLs are saved as time *remaining*, so
/// they resume counting from the moment of loading.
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
/// store.set("greeting", b"hello".to_vec());
/// store.set_with_ttl("session", b"abc".to_vec(), Duration::from_secs(30));
/// assert_eq!(store.len(), 2);
///
/// clock.advance_millis(30_000);
/// assert_eq!(store.get("session"), None);
/// assert_eq!(store.get("greeting"), Some(b"hello".to_vec()));
/// assert_eq!(store.len(), 1);
/// ```
#[derive(Debug)]
pub struct Store<C> {
    clock: C,
    entries: HashMap<String, Entry>,
}

impl<C: Clock> Store<C> {
    /// Creates an empty store that reads time from `clock`.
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

    /// Stores `value` under `key`, expiring `ttl` from now.
    ///
    /// Replaces any existing value for `key`, including its expiry. See the
    /// [type-level docs](Self#expiry-semantics) for how `ttl` is rounded.
    pub fn set_with_ttl(
        &mut self,
        key: impl Into<String>,
        value: impl Into<Vec<u8>>,
        ttl: Duration,
    ) {
        let expires_at = self.clock.now_millis().saturating_add(ttl_millis(ttl));
        self.insert(key.into(), value.into(), Some(expires_at));
    }

    /// Returns a copy of the value for `key`, or `None` if missing or expired.
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let now = self.clock.now_millis();
        self.entries
            .get(key)
            .filter(|entry| entry.is_live(now))
            .map(|entry| entry.value.clone())
    }

    /// Removes `key`, returning whether a live value was removed.
    ///
    /// An expired value for `key` is also discarded, but reports `false`.
    pub fn delete(&mut self, key: &str) -> bool {
        let now = self.clock.now_millis();
        self.entries
            .remove(key)
            .is_some_and(|entry| entry.is_live(now))
    }

    /// Returns the number of live (unexpired) keys.
    ///
    /// This scans every stored entry, so it is linear in the store's size.
    pub fn len(&self) -> usize {
        let now = self.clock.now_millis();
        self.entries
            .values()
            .filter(|entry| entry.is_live(now))
            .count()
    }

    /// Returns `true` if the store holds no live keys.
    pub fn is_empty(&self) -> bool {
        let now = self.clock.now_millis();
        !self.entries.values().any(|entry| entry.is_live(now))
    }

    fn insert(&mut self, key: String, value: Vec<u8>, expires_at: Option<u64>) {
        self.entries.insert(key, Entry { value, expires_at });
    }
}

/// Converts `ttl` to whole milliseconds, rounding up and saturating at `u64::MAX`.
fn ttl_millis(ttl: Duration) -> u64 {
    let millis = ttl.as_nanos().div_ceil(1_000_000);
    u64::try_from(millis).unwrap_or(u64::MAX)
}
