//! A thread-safe, cloneable handle to a [`Store`].

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::clock::Clock;
use crate::store::{Batch, BatchError, Store};

/// A [`Store`] that can be used from many threads at once.
///
/// `SharedStore` is a handle: [`Clone`] is cheap and every clone refers to the
/// same underlying store and the same hit/miss counters. Give each thread or
/// component its own clone.
///
/// Reads ([`get`](Self::get)) run concurrently with each other; writes
/// ([`set`](Self::set), [`apply`](Self::apply)) take exclusive access, so a
/// batch is never observed half-applied.
///
/// # Panics
///
/// Every method panics if a previous call panicked while holding the internal
/// lock (for example because the [`Clock`] panicked), since the store can no
/// longer be assumed consistent.
///
/// # Examples
///
/// ```
/// use std::thread;
/// use kvlite::{SharedStore, Store};
/// use kvlite::clock::SystemClock;
///
/// let shared = SharedStore::new(Store::new(SystemClock));
///
/// thread::scope(|s| {
///     for i in 0..4 {
///         let shared = shared.clone();
///         s.spawn(move || shared.set(format!("worker-{i}"), b"done".to_vec()));
///     }
/// });
///
/// assert_eq!(shared.get("worker-2"), Some(b"done".to_vec()));
/// assert_eq!(shared.get("worker-9"), None);
/// assert_eq!((shared.hits(), shared.misses()), (1, 1));
/// ```
pub struct SharedStore<C> {
    inner: Arc<Inner<C>>,
}

struct Inner<C> {
    store: RwLock<Store<C>>,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl<C: Clock> SharedStore<C> {
    /// Wraps `store` for shared use, with hit and miss counters at zero.
    pub fn new(store: Store<C>) -> Self {
        Self {
            inner: Arc::new(Inner { store: RwLock::new(store), hits: AtomicU64::new(0), misses: AtomicU64::new(0) }),
        }
    }

    /// Returns a copy of the value for `key`, like [`Store::get`].
    ///
    /// Increments [`hits`](Self::hits) if a live value was found and
    /// [`misses`](Self::misses) otherwise.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let value = self.read().get(key);
        let counter = if value.is_some() { &self.inner.hits } else { &self.inner.misses };
        counter.fetch_add(1, Ordering::Relaxed);
        value
    }

    /// Stores `value` under `key` with no expiry, like [`Store::set`].
    pub fn set(&self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.write().set(key, value);
    }

    /// Applies `batch` all-or-nothing, like [`Store::apply`].
    ///
    /// Other threads see either none or all of the batch's changes.
    ///
    /// # Errors
    ///
    /// Returns a [`BatchError`] naming the offending key if a removal targets a
    /// key with no live value; the store is then left unchanged.
    pub fn apply(&self, batch: Batch) -> Result<(), BatchError> {
        self.write().apply(batch)
    }

    /// Returns how many [`get`](Self::get) calls found a live value.
    ///
    /// Counts calls made through any clone of this handle.
    #[must_use]
    pub fn hits(&self) -> u64 {
        self.inner.hits.load(Ordering::Relaxed)
    }

    /// Returns how many [`get`](Self::get) calls found no live value.
    ///
    /// Counts calls made through any clone of this handle.
    #[must_use]
    pub fn misses(&self) -> u64 {
        self.inner.misses.load(Ordering::Relaxed)
    }

    fn read(&self) -> RwLockReadGuard<'_, Store<C>> {
        self.inner.store.read().expect("store lock poisoned: an earlier operation panicked")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Store<C>> {
        self.inner.store.write().expect("store lock poisoned: an earlier operation panicked")
    }
}

impl<C> Clone for SharedStore<C> {
    fn clone(&self) -> Self {
        Self { inner: Arc::clone(&self.inner) }
    }
}

impl<C: Clock> From<Store<C>> for SharedStore<C> {
    fn from(store: Store<C>) -> Self {
        Self::new(store)
    }
}

impl<C> fmt::Debug for SharedStore<C> {
    // Shows only the counters: values may be sensitive, and taking the lock
    // here could block or deadlock.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SharedStore")
            .field("hits", &self.inner.hits.load(Ordering::Relaxed))
            .field("misses", &self.inner.misses.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}
