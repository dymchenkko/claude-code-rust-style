//! A thread-safe, cheaply cloneable handle to a [`Store`].

use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use crate::clock::{Clock, SystemClock};
use crate::{ApplyError, Batch, SaveError, Store};

/// A [`Store`] that can be used from many threads at once.
///
/// Cloning a `SharedStore` is cheap and gives another handle to the *same*
/// store, so the usual pattern is to create one and hand a clone to each
/// thread or task. It is also [`Sync`], so `&SharedStore` works too.
///
/// Every method behaves exactly like the [`Store`] method of the same name and
/// is atomic with respect to all other calls: in particular, other threads
/// never observe a [`Batch`] partly applied. Reads (`get`, `len`, `is_empty`,
/// `save`) can run concurrently with each other; writes run one at a time and
/// exclude reads while they run.
///
/// `SharedStore` also counts [`get`](Self::get) calls that found a value
/// ([`hits`](Self::hits)) and that did not ([`misses`](Self::misses)).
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
/// thread::spawn(move || writer.set("k", b"v".to_vec())).join().unwrap();
///
/// assert_eq!(shared.get("k"), Some(b"v".to_vec()));
/// assert_eq!(shared.get("other"), None);
/// assert_eq!((shared.hits(), shared.misses()), (1, 1));
/// ```
pub struct SharedStore<C = SystemClock> {
    inner: Arc<Inner<C>>,
}

struct Inner<C> {
    store: RwLock<Store<C>>,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl<C> Clone for SharedStore<C> {
    fn clone(&self) -> Self {
        Self { inner: Arc::clone(&self.inner) }
    }
}

impl<C: Clock> SharedStore<C> {
    /// Wraps `store` so it can be shared between threads. Both counters start at 0.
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

    /// Returns a copy of the value stored under `key`, or `None` if it is
    /// missing or expired. See [`Store::get`].
    ///
    /// Counts as a [hit](Self::hits) if a value is returned and a
    /// [miss](Self::misses) otherwise.
    #[must_use]
    pub fn get(&self, key: impl AsRef<str>) -> Option<Vec<u8>> {
        let value = self.read().get(key);
        let counter = if value.is_some() { &self.inner.hits } else { &self.inner.misses };
        counter.fetch_add(1, Ordering::Relaxed);
        value
    }

    /// Stores `value` under `key` with no expiry. See [`Store::set`].
    pub fn set(&self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.write().set(key, value);
    }

    /// Stores `value` under `key`, expiring `ttl` after now. See [`Store::set_with_ttl`].
    pub fn set_with_ttl(&self, key: impl Into<String>, value: impl Into<Vec<u8>>, ttl: Duration) {
        self.write().set_with_ttl(key, value, ttl);
    }

    /// Removes `key`, returning `true` if it held a live value. See [`Store::delete`].
    pub fn delete(&self, key: impl AsRef<str>) -> bool {
        self.write().delete(key)
    }

    /// Applies every change in `batch`, in order, or none of them. See [`Store::apply`].
    ///
    /// No other thread can observe the store between two changes of the batch.
    ///
    /// # Errors
    ///
    /// Returns an [`ApplyError`] naming the key if a removal targets a key with
    /// no live value; the store is then unchanged.
    pub fn apply(&self, batch: Batch) -> Result<(), ApplyError> {
        self.write().apply(batch)
    }

    /// Returns the number of live keys. See [`Store::len`].
    ///
    /// This scans every entry while holding a read lock, so it is `O(n)`.
    #[must_use]
    pub fn len(&self) -> usize {
        self.read().len()
    }

    /// Returns `true` if the store holds no live keys. See [`Store::is_empty`].
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.read().is_empty()
    }

    /// Frees memory held by expired entries. See [`Store::purge_expired`].
    ///
    /// This scans every entry while holding the write lock, blocking all other
    /// calls until it finishes.
    pub fn purge_expired(&self) {
        self.write().purge_expired();
    }

    /// Writes a consistent snapshot of all live keys to `path`. See [`Store::save`].
    ///
    /// Holds a read lock for the whole save, including file I/O, so writers
    /// wait until it finishes while readers can continue.
    ///
    /// # Errors
    ///
    /// Returns a [`SaveError`] if writing the file fails.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), SaveError> {
        self.read().save(path)
    }

    /// Returns how many [`get`](Self::get) calls have returned a value.
    #[must_use]
    pub fn hits(&self) -> u64 {
        self.inner.hits.load(Ordering::Relaxed)
    }

    /// Returns how many [`get`](Self::get) calls have returned `None`.
    #[must_use]
    pub fn misses(&self) -> u64 {
        self.inner.misses.load(Ordering::Relaxed)
    }

    // A poisoned lock means a thread panicked while holding it. The only code
    // that runs under the lock is `Store`'s own methods, which read the clock
    // before mutating anything and never leave the map half-updated, so the
    // store is still consistent and it is safe to keep using it.
    fn read(&self) -> RwLockReadGuard<'_, Store<C>> {
        self.inner.store.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, Store<C>> {
        self.inner.store.write().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<C: Clock> From<Store<C>> for SharedStore<C> {
    fn from(store: Store<C>) -> Self {
        Self::new(store)
    }
}

/// Shows only the counters; values may be sensitive and the lock is not taken.
impl<C> fmt::Debug for SharedStore<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SharedStore")
            .field("hits", &self.inner.hits.load(Ordering::Relaxed))
            .field("misses", &self.inner.misses.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{self, AssertUnwindSafe};
    use std::sync::atomic::AtomicBool;
    use std::thread;

    use super::*;
    use crate::clock::ManualClock;

    fn shared() -> (ManualClock, SharedStore<ManualClock>) {
        let clock = ManualClock::new();
        (clock.clone(), SharedStore::new(Store::new(clock)))
    }

    #[test]
    fn wraps_existing_store_contents() {
        let mut store = Store::new(ManualClock::new());
        store.set("k", b"v".to_vec());
        let shared = SharedStore::from(store);
        assert_eq!(shared.get("k"), Some(b"v".to_vec()));
        assert_eq!(shared.len(), 1);
    }

    #[test]
    fn methods_match_store_semantics() {
        let (clock, shared) = shared();
        assert!(shared.is_empty());
        shared.set("a", b"1".to_vec());
        shared.set_with_ttl("b", b"2".to_vec(), Duration::from_millis(10));
        assert_eq!(shared.len(), 2);

        clock.advance_millis(10);
        assert_eq!(shared.get("b"), None);
        assert_eq!(shared.len(), 1);
        assert!(!shared.delete("b"));
        assert!(shared.delete("a"));
        assert!(shared.is_empty());
    }

    #[test]
    fn apply_is_all_or_nothing() {
        let (_, shared) = shared();
        let mut bad = Batch::new();
        bad.put("a", b"1".to_vec());
        bad.remove("missing");
        assert_eq!(shared.apply(bad).unwrap_err().key(), "missing");
        assert!(shared.is_empty());

        let mut good = Batch::new();
        good.put("a", b"1".to_vec());
        shared.apply(good).unwrap();
        assert_eq!(shared.get("a"), Some(b"1".to_vec()));
    }

    #[test]
    fn counts_hits_and_misses() {
        let (clock, shared) = shared();
        assert_eq!((shared.hits(), shared.misses()), (0, 0));

        shared.set("k", b"v".to_vec());
        shared.set_with_ttl("t", b"v".to_vec(), Duration::from_millis(1));
        let _ = shared.get("k");
        let _ = shared.get("k");
        let _ = shared.get("t");
        let _ = shared.get("nope");
        clock.advance_millis(1);
        let _ = shared.get("t"); // Expired counts as a miss.
        assert_eq!((shared.hits(), shared.misses()), (3, 2));

        // Other operations don't count.
        let _ = shared.len();
        shared.delete("k");
        assert_eq!((shared.hits(), shared.misses()), (3, 2));
    }

    #[test]
    fn clones_share_data_and_counters() {
        let (_, a) = shared();
        let b = a.clone();
        a.set("k", b"v".to_vec());
        assert_eq!(b.get("k"), Some(b"v".to_vec()));
        assert_eq!(a.get("x"), None);
        assert_eq!((a.hits(), a.misses()), (1, 1));
        assert_eq!((b.hits(), b.misses()), (1, 1));
    }

    #[test]
    fn concurrent_writers_and_readers_lose_nothing() {
        const THREADS: usize = 8;
        const PER_THREAD: usize = 500;
        let (_, shared) = shared();

        thread::scope(|s| {
            for t in 0..THREADS {
                let shared = &shared;
                s.spawn(move || {
                    for i in 0..PER_THREAD {
                        let key = format!("{t}-{i}");
                        shared.set(key.as_str(), key.clone().into_bytes());
                        assert_eq!(shared.get(&key), Some(key.into_bytes()));
                        assert_eq!(shared.get(format!("absent-{t}-{i}")), None);
                    }
                });
            }
        });

        assert_eq!(shared.len(), THREADS * PER_THREAD);
        let total = (THREADS * PER_THREAD) as u64;
        assert_eq!((shared.hits(), shared.misses()), (total, total));
    }

    #[test]
    fn readers_never_see_a_partly_applied_batch() {
        // A batch moves a single token between two keys, so exactly one key
        // is live at every moment unless a batch is observed half-applied.
        let (_, shared) = shared();
        shared.set("left", b"token".to_vec());
        let done = AtomicBool::new(false);

        thread::scope(|s| {
            s.spawn(|| {
                for i in 0..2_000 {
                    let (from, to) = if i % 2 == 0 { ("left", "right") } else { ("right", "left") };
                    let mut batch = Batch::new();
                    batch.remove(from);
                    batch.put(to, b"token".to_vec());
                    shared.apply(batch).unwrap();
                }
                done.store(true, Ordering::SeqCst);
            });
            for _ in 0..4 {
                s.spawn(|| {
                    while !done.load(Ordering::SeqCst) {
                        assert_eq!(shared.len(), 1);
                    }
                });
            }
        });
        assert_eq!(shared.get("left"), Some(b"token".to_vec()));
    }

    #[test]
    fn concurrent_failed_batches_change_nothing() {
        let (_, shared) = shared();
        shared.set("keep", b"v".to_vec());
        thread::scope(|s| {
            for t in 0..4 {
                let shared = &shared;
                s.spawn(move || {
                    for i in 0..200 {
                        let mut batch = Batch::new();
                        batch.put(format!("junk-{t}-{i}"), b"x".to_vec());
                        batch.remove("keep");
                        batch.remove("keep");
                        assert!(shared.apply(batch).is_err());
                    }
                });
            }
        });
        assert_eq!(shared.len(), 1);
        assert_eq!(shared.get("keep"), Some(b"v".to_vec()));
    }

    #[test]
    fn keeps_working_after_a_panicking_clock() {
        /// A clock that panics on demand, to poison the lock mid-operation.
        #[derive(Clone)]
        struct FlakyClock(Arc<AtomicBool>);
        impl Clock for FlakyClock {
            fn now_millis(&self) -> u64 {
                assert!(!self.0.load(Ordering::SeqCst), "clock failure");
                0
            }
        }

        let fail = Arc::new(AtomicBool::new(false));
        let shared = SharedStore::new(Store::new(FlakyClock(Arc::clone(&fail))));
        shared.set("k", b"v".to_vec());

        fail.store(true, Ordering::SeqCst);
        let mut batch = Batch::new();
        batch.remove("k");
        let result = panic::catch_unwind(AssertUnwindSafe(|| shared.apply(batch)));
        assert!(result.is_err());
        fail.store(false, Ordering::SeqCst);

        assert_eq!(shared.get("k"), Some(b"v".to_vec()));
        shared.set("k2", b"v2".to_vec());
        assert_eq!(shared.len(), 2);
    }

    #[test]
    fn save_writes_a_loadable_snapshot() {
        let dir = std::env::temp_dir().join(format!("kvlite-shared-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("store.kvlite");

        let (_, shared) = shared();
        shared.set("k", b"v".to_vec());
        shared.save(&path).unwrap();
        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn debug_shows_counters_only() {
        let (_, shared) = shared();
        shared.set("k", b"secret".to_vec());
        let _ = shared.get("k");
        let debug = format!("{shared:?}");
        assert!(debug.contains("hits: 1") && debug.contains("misses: 0"), "{debug}");
        assert!(!debug.contains("115, 101"), "{debug}");
    }

    #[test]
    fn is_send_sync_and_static() {
        fn check<T: Send + Sync + 'static>() {}
        check::<SharedStore<SystemClock>>();
        check::<SharedStore<ManualClock>>();
    }
}
