//! [`SharedStore`], a thread-safe handle to a [`Store`] with hit/miss counters.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::clock::Clock;
use crate::{Batch, BatchError, Store};

/// A [`Store`] that many threads can use at once.
///
/// `SharedStore` is a cheap handle: [`Clone`] produces another handle to the
/// *same* store and counters, so hand one clone to each request handler,
/// background task or exporter.
///
/// Reads ([`get`](Self::get)) run concurrently with each other; writes
/// ([`set`](Self::set), [`apply`](Self::apply)) take exclusive access. Each
/// call is atomic: a reader never observes half of a batch, and a batch is
/// validated and applied without any other write in between.
///
/// [`hits`](Self::hits) and [`misses`](Self::misses) count `get` calls that
/// did and did not find a live value. Every call is counted exactly once, but
/// the two counters are read independently, so a snapshot of both taken while
/// other threads call `get` may not correspond to a single instant.
///
/// # Examples
///
/// ```
/// use std::thread;
/// use kvlite::{SharedStore, Store};
/// use kvlite::clock::SystemClock;
///
/// let shared = SharedStore::new(Store::new(SystemClock));
/// shared.set("config", b"v1".to_vec());
///
/// let handles: Vec<_> = (0..4)
///     .map(|_| {
///         let shared = shared.clone();
///         thread::spawn(move || shared.get("config"))
///     })
///     .collect();
/// for handle in handles {
///     assert_eq!(handle.join().unwrap(), Some(b"v1".to_vec()));
/// }
/// assert_eq!(shared.hits(), 4);
/// assert_eq!(shared.misses(), 0);
/// ```
///
/// # Panics
///
/// If a thread panics while holding the store's lock, every later call on any
/// handle panics too (see [`std::sync::RwLock`] poisoning). A panic there
/// indicates a bug, and the store's state can no longer be trusted.
pub struct SharedStore<C> {
    inner: Arc<Inner<C>>,
}

struct Inner<C> {
    store: RwLock<Store<C>>,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl<C: Clock> SharedStore<C> {
    /// Wraps `store` for shared use, with both counters at zero.
    pub fn new(store: Store<C>) -> Self {
        Self {
            inner: Arc::new(Inner {
                store: RwLock::new(store),
                hits: AtomicU64::new(0),
                misses: AtomicU64::new(0),
            }),
        }
    }

    /// Returns a copy of the value for `key`, or `None` if missing or expired.
    ///
    /// Counts as a [hit](Self::hits) if a value is returned and as a
    /// [miss](Self::misses) otherwise.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let value = self.read().get(key);
        let counter = if value.is_some() {
            &self.inner.hits
        } else {
            &self.inner.misses
        };
        // Counters are independent statistics that guard no other memory.
        counter.fetch_add(1, Ordering::Relaxed);
        value
    }

    /// Stores `value` under `key` with no expiry, like [`Store::set`].
    pub fn set(&self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.write().set(key, value);
    }

    /// Applies every change in `batch` in order, or none of them, like [`Store::apply`].
    ///
    /// # Errors
    ///
    /// Returns a [`BatchError`] if a `remove` in `batch` names a key with no
    /// live value at that point; the store is left unchanged.
    pub fn apply(&self, batch: Batch) -> Result<(), BatchError> {
        self.write().apply(batch)
    }

    /// Returns how many [`get`](Self::get) calls found a live value.
    #[must_use]
    pub fn hits(&self) -> u64 {
        self.inner.hits.load(Ordering::Relaxed)
    }

    /// Returns how many [`get`](Self::get) calls found no live value.
    #[must_use]
    pub fn misses(&self) -> u64 {
        self.inner.misses.load(Ordering::Relaxed)
    }

    fn read(&self) -> RwLockReadGuard<'_, Store<C>> {
        self.inner
            .store
            .read()
            .expect("store lock poisoned: a thread panicked while holding it")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Store<C>> {
        self.inner
            .store
            .write()
            .expect("store lock poisoned: a thread panicked while holding it")
    }
}

impl<C> Clone for SharedStore<C> {
    /// Returns another handle to the same store and counters.
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

// Hand-written so that formatting a handle neither locks the store nor dumps its values.
impl<C> fmt::Debug for SharedStore<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SharedStore")
            .field("hits", &self.inner.hits.load(Ordering::Relaxed))
            .field("misses", &self.inner.misses.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}
