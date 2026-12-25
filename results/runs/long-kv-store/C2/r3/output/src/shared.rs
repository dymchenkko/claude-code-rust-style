//! A thread-safe handle to a [`Store`].

use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use crate::batch::{ApplyError, Batch};
use crate::clock::Clock;
use crate::persist::{SaveError, write_encoded};
use crate::store::Store;

/// A [`Store`] that can be used from many threads at once.
///
/// `SharedStore` is a cheap handle: [`clone`](Clone::clone) it to give each
/// thread or component its own copy. All clones share the same data and the
/// same hit and miss counters.
///
/// Every method has the same meaning as the [`Store`] method of the same name.
/// Each call is atomic: in particular, other threads never observe a
/// partially applied [`Batch`]. Reads run in parallel with each other; writes
/// take exclusive access for as long as the call lasts.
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
/// let handle = shared.clone();
/// thread::spawn(move || {
///     assert_eq!(handle.get("config"), Some(b"v1".to_vec()));
/// })
/// .join()
/// .unwrap();
///
/// assert_eq!(shared.hits(), 1);
/// ```
pub struct SharedStore<C> {
    inner: Arc<Inner<C>>,
}

struct Inner<C> {
    store: RwLock<Store<C>>,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl<C> Clone for SharedStore<C> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<C: Clock> SharedStore<C> {
    /// Wraps `store` so it can be shared between threads. Both counters start at zero.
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

    /// Returns a copy of the value for `key`, or `None` if it is missing or expired.
    ///
    /// Counts as a hit if a value is returned and as a miss otherwise.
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

    /// Stores `value` under `key` with no expiry. See [`Store::set`].
    pub fn set(&self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.write().set(key, value);
    }

    /// Stores `value` under `key`, expiring `ttl` after now. See [`Store::set_with_ttl`].
    pub fn set_with_ttl(&self, key: impl Into<String>, value: impl Into<Vec<u8>>, ttl: Duration) {
        self.write().set_with_ttl(key, value, ttl);
    }

    /// Removes `key`, returning `true` if a live value was removed. See [`Store::delete`].
    #[expect(clippy::must_use_candidate, reason = "called for its side effect")]
    pub fn delete(&self, key: &str) -> bool {
        self.write().delete(key)
    }

    /// Applies every change in `batch`, in order, or none of them. See [`Store::apply`].
    ///
    /// No other thread can observe the store between the changes of a batch.
    ///
    /// # Errors
    ///
    /// Returns an [`ApplyError`] if a removal names a key with no live value;
    /// the store is then unchanged.
    pub fn apply(&self, batch: Batch) -> Result<(), ApplyError> {
        self.write().apply(batch)
    }

    /// Returns the number of live keys. See [`Store::len`].
    #[must_use]
    pub fn len(&self) -> usize {
        self.read().len()
    }

    /// Returns `true` if there are no live keys.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.read().is_empty()
    }

    /// Frees memory held by expired entries. See [`Store::remove_expired`].
    ///
    /// This holds exclusive access while it scans every entry, so other calls
    /// wait for it to finish.
    #[expect(clippy::must_use_candidate, reason = "called for its side effect")]
    pub fn remove_expired(&self) -> usize {
        self.write().remove_expired()
    }

    /// Writes all live keys to `path`. See [`Store::save`].
    ///
    /// The contents are captured under a read lock, which is released before
    /// any file I/O so that slow disks do not block writers.
    ///
    /// # Errors
    ///
    /// Returns a [`SaveError`] if writing the file fails.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), SaveError> {
        let bytes = self.read().encode();
        write_encoded(path.as_ref(), &bytes)
    }

    /// Returns the number of [`get`](Self::get) calls that returned a value.
    #[must_use]
    pub fn hits(&self) -> u64 {
        self.inner.hits.load(Ordering::Relaxed)
    }

    /// Returns the number of [`get`](Self::get) calls that returned `None`.
    #[must_use]
    pub fn misses(&self) -> u64 {
        self.inner.misses.load(Ordering::Relaxed)
    }

    // `Store` methods never leave it inconsistent when they panic (the only
    // panics possible are from the user's `Clock`, which is always read before
    // any change is made), so a poisoned lock is safe to keep using. Doing so
    // means one panicking thread cannot take down every other user of the store.

    fn read(&self) -> RwLockReadGuard<'_, Store<C>> {
        self.inner
            .store
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, Store<C>> {
        self.inner
            .store
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl<C> fmt::Debug for SharedStore<C> {
    // Keys and values may be sensitive, so only the counters are shown.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SharedStore")
            .field("hits", &self.inner.hits.load(Ordering::Relaxed))
            .field("misses", &self.inner.misses.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;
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
        let s = SharedStore::new(store);
        assert_eq!(s.get("k"), Some(b"v".to_vec()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn set_get_and_ttl_behave_like_store() {
        let (clock, s) = shared();
        s.set("k", b"v".to_vec());
        s.set_with_ttl("t", b"x".to_vec(), Duration::from_millis(10));
        assert_eq!(s.get("k"), Some(b"v".to_vec()));
        assert_eq!(s.get("t"), Some(b"x".to_vec()));
        clock.advance_millis(10);
        assert_eq!(s.get("t"), None);
        assert_eq!(s.len(), 1);
        assert_eq!(s.remove_expired(), 1);
        assert!(s.delete("k"));
        assert!(!s.delete("k"));
        assert!(s.is_empty());
    }

    #[test]
    fn hits_and_misses_count_get_results() {
        let (clock, s) = shared();
        assert_eq!((s.hits(), s.misses()), (0, 0));
        s.set("k", b"v".to_vec());
        s.set_with_ttl("t", b"v".to_vec(), Duration::from_millis(1));
        let _ = s.get("k");
        let _ = s.get("k");
        let _ = s.get("t");
        let _ = s.get("missing");
        clock.advance_millis(1);
        let _ = s.get("t"); // expired: a miss
        assert_eq!((s.hits(), s.misses()), (3, 2));
    }

    #[test]
    fn only_get_affects_counters() {
        let (_, s) = shared();
        s.set("k", b"v".to_vec());
        let _ = s.delete("missing");
        let _ = s.len();
        let mut b = Batch::new();
        b.remove("missing");
        let _ = s.apply(b);
        assert_eq!((s.hits(), s.misses()), (0, 0));
    }

    #[test]
    fn apply_is_all_or_nothing() {
        let (_, s) = shared();
        s.set("a", b"1".to_vec());
        let mut b = Batch::new();
        b.put("b", b"2".to_vec());
        b.remove("missing");
        let err = s.apply(b).unwrap_err();
        assert_eq!(err.key(), "missing");
        assert_eq!(s.get("b"), None);

        let mut b = Batch::new();
        b.put("b", b"2".to_vec());
        b.remove("a");
        s.apply(b).unwrap();
        assert_eq!(s.get("a"), None);
        assert_eq!(s.get("b"), Some(b"2".to_vec()));
    }

    #[test]
    fn clones_share_data_and_counters() {
        let (_, s) = shared();
        let other = s.clone();
        other.set("k", b"v".to_vec());
        assert_eq!(s.get("k"), Some(b"v".to_vec()));
        let _ = other.get("nope");
        assert_eq!((s.hits(), s.misses()), (1, 1));
        assert_eq!((other.hits(), other.misses()), (1, 1));
    }

    #[test]
    fn counters_are_exact_under_concurrency() {
        const THREADS: u64 = 8;
        const GETS: u64 = 2_000;
        let (_, s) = shared();
        s.set("present", b"v".to_vec());
        thread::scope(|scope| {
            for _ in 0..THREADS {
                let s = s.clone();
                scope.spawn(move || {
                    for i in 0..GETS {
                        let key = if i % 2 == 0 { "present" } else { "absent" };
                        let _ = s.get(key);
                    }
                });
            }
        });
        assert_eq!(s.hits(), THREADS * GETS / 2);
        assert_eq!(s.misses(), THREADS * GETS / 2);
    }

    #[test]
    fn concurrent_writers_do_not_lose_updates() {
        const THREADS: usize = 8;
        const KEYS: usize = 500;
        let (_, s) = shared();
        thread::scope(|scope| {
            for t in 0..THREADS {
                let s = &s;
                scope.spawn(move || {
                    for k in 0..KEYS {
                        s.set(format!("{t}-{k}"), vec![u8::try_from(t).unwrap()]);
                    }
                });
            }
        });
        assert_eq!(s.len(), THREADS * KEYS);
        assert_eq!(s.get("3-499"), Some(vec![3]));
    }

    #[test]
    fn exactly_one_concurrent_batch_claims_a_key() {
        const THREADS: usize = 16;
        let (_, s) = shared();
        s.set("token", b"t".to_vec());
        let barrier = Barrier::new(THREADS);
        let successes: usize = thread::scope(|scope| {
            let handles: Vec<_> = (0..THREADS)
                .map(|t| {
                    let (s, barrier) = (&s, &barrier);
                    scope.spawn(move || {
                        let mut b = Batch::new();
                        b.remove("token");
                        b.put(format!("owner-{t}"), Vec::new());
                        barrier.wait();
                        s.apply(b).is_ok()
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| usize::from(h.join().unwrap()))
                .sum()
        });
        assert_eq!(successes, 1);
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn readers_never_see_a_partial_batch() {
        // Each batch passes through states with zero live keys; a reader that
        // saw the store partway through a batch would observe `len() == 0`.
        let (_, s) = shared();
        s.set("a", vec![0]);
        let stop = std::sync::atomic::AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                for i in 0..2_000u32 {
                    let mut b = Batch::new();
                    b.remove("a");
                    b.put("b", i.to_le_bytes().to_vec());
                    b.remove("b");
                    b.put("a", i.to_le_bytes().to_vec());
                    s.apply(b).unwrap();
                }
                stop.store(true, Ordering::Relaxed);
            });
            for _ in 0..4 {
                scope.spawn(|| {
                    while !stop.load(Ordering::Relaxed) {
                        // Between batches exactly one key ("a") exists.
                        assert_eq!(s.len(), 1);
                    }
                });
            }
        });
    }

    #[test]
    fn save_and_load_round_trip() {
        let path = std::env::temp_dir().join(format!("kvlite-shared-{}.kv", std::process::id()));
        let (_, s) = shared();
        s.set("k", b"v".to_vec());
        s.save(&path).unwrap();
        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn survives_a_panic_in_another_thread() {
        let (_, s) = shared();
        s.set("k", b"v".to_vec());
        let s2 = s.clone();
        let result = thread::spawn(move || {
            let _guard = s2.write();
            panic!("simulated failure while holding the lock");
        })
        .join();
        assert!(result.is_err());
        assert!(s.inner.store.is_poisoned());
        assert_eq!(s.get("k"), Some(b"v".to_vec()));
        s.set("k2", b"v2".to_vec());
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn debug_does_not_leak_contents() {
        let (_, s) = shared();
        s.set("secret", b"secret".to_vec());
        let _ = s.get("secret");
        let out = format!("{s:?}");
        assert!(!out.contains("secret"), "{out}");
        assert!(out.contains("hits: 1"), "{out}");
    }

    #[test]
    fn is_send_sync() {
        fn check<T: Send + Sync + 'static>() {}
        check::<SharedStore<ManualClock>>();
        check::<SharedStore<crate::clock::SystemClock>>();
    }
}
