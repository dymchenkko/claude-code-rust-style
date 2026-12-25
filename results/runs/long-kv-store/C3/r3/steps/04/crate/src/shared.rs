//! A thread-safe, cloneable handle to a [`Store`].

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::clock::Clock;
use crate::{Batch, BatchError, Store};

/// A [`Store`] that many threads can use at once.
///
/// Cloning a `SharedStore` is cheap and yields another handle to the same store and the
/// same hit/miss counters, so each thread or component can hold its own clone.
///
/// Every operation is atomic with respect to every other: a [`get`](Self::get) never
/// observes a half-applied [`Batch`]. Reads run concurrently with each other; writes
/// ([`set`](Self::set), [`apply`](Self::apply)) wait for in-progress reads and run one at
/// a time.
///
/// # Panics
///
/// The store is guarded by a lock. If a thread panics while holding it (for example
/// because the [`Clock`] panicked), every later operation on any handle panics too.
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
/// let writer = shared.clone();
/// thread::spawn(move || writer.set("greeting", b"hello".to_vec()))
///     .join()
///     .unwrap();
///
/// assert_eq!(shared.get("greeting"), Some(b"hello".to_vec()));
/// assert_eq!(shared.get("missing"), None);
/// assert_eq!((shared.hits(), shared.misses()), (1, 1));
/// ```
#[derive(Debug)]
pub struct SharedStore<C> {
    inner: Arc<Inner<C>>,
}

#[derive(Debug)]
struct Inner<C> {
    store: RwLock<Store<C>>,
    hits: AtomicU64,
    misses: AtomicU64,
}

// Implemented by hand: deriving would needlessly require `C: Clone`.
impl<C> Clone for SharedStore<C> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<C: Clock> SharedStore<C> {
    /// Wraps `store` for shared use, with both counters at zero.
    #[must_use]
    pub fn new(store: Store<C>) -> Self {
        Self {
            inner: Arc::new(Inner {
                store: RwLock::new(store),
                hits: AtomicU64::new(0),
                misses: AtomicU64::new(0),
            }),
        }
    }

    /// Returns a copy of the live value under `key`, like [`Store::get`].
    ///
    /// Counts a [hit](Self::hits) if a value was found, otherwise a [miss](Self::misses).
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let value = self.read().get(key);
        let counter = if value.is_some() {
            &self.inner.hits
        } else {
            &self.inner.misses
        };
        counter.fetch_add(1, Ordering::Relaxed);
        value
    }

    /// Stores `value` under `key` with no expiry, like [`Store::set`].
    pub fn set(&self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        let (key, value) = (key.into(), value.into());
        self.write().set(key, value);
    }

    /// Applies all changes in `batch` or none of them, like [`Store::apply`].
    ///
    /// Other threads observe either the store before the batch or after it, never a mix.
    ///
    /// # Errors
    ///
    /// Returns a [`BatchError`] if a removal finds no live value; the store is unchanged.
    pub fn apply(&self, batch: Batch) -> Result<(), BatchError> {
        self.write().apply(batch)
    }

    /// Returns how many [`get`](Self::get) calls on any handle have found a value.
    ///
    /// The count is exact once concurrent calls have finished. While calls are running it
    /// may lag slightly behind, and it is not synchronized with [`misses`](Self::misses).
    #[must_use]
    pub fn hits(&self) -> u64 {
        self.inner.hits.load(Ordering::Relaxed)
    }

    /// Returns how many [`get`](Self::get) calls on any handle have found no live value.
    ///
    /// The same consistency notes apply as for [`hits`](Self::hits).
    #[must_use]
    pub fn misses(&self) -> u64 {
        self.inner.misses.load(Ordering::Relaxed)
    }

    fn read(&self) -> RwLockReadGuard<'_, Store<C>> {
        self.inner.store.read().expect(POISONED)
    }

    fn write(&self) -> RwLockWriteGuard<'_, Store<C>> {
        self.inner.store.write().expect(POISONED)
    }
}

const POISONED: &str = "kvlite store lock poisoned: another thread panicked while using the store";
