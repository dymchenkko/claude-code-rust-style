//! A thread-safe, cheaply cloneable handle to a [`Store`]: [`SharedStore`].

use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use crate::batch::{ApplyError, Batch};
use crate::clock::Clock;
use crate::persist::{self, SaveError};
use crate::store::Store;

/// A [`Store`] that many threads can use at once.
///
/// `SharedStore` is a handle: cloning it is cheap and every clone refers to
/// the same underlying store and the same hit/miss counters. Give each
/// thread or component its own clone.
///
/// Each method has the same meaning as the [`Store`] method of the same name
/// and is atomic with respect to every other method: in particular a
/// [`Batch`] passed to [`apply`](Self::apply) is either seen in full by other
/// threads or not at all. Reads run concurrently with each other; writes take
/// exclusive access for the duration of one call.
///
/// # Examples
///
/// ```
/// use std::thread;
/// use kvlite::{SharedStore, Store};
/// use kvlite::clock::SystemClock;
///
/// let shared = SharedStore::new(Store::new(SystemClock));
/// let writer = shared.clone();
/// thread::spawn(move || writer.set("k", b"v".to_vec())).join().unwrap();
///
/// assert_eq!(shared.get("k"), Some(b"v".to_vec()));
/// assert_eq!(shared.get("other"), None);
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

// Manual impl: `#[derive(Clone)]` would needlessly require `C: Clone`.
impl<C> Clone for SharedStore<C> {
    fn clone(&self) -> Self {
        Self { inner: Arc::clone(&self.inner) }
    }
}

impl<C: Clock> SharedStore<C> {
    /// Wraps `store` so it can be shared between threads.
    pub fn new(store: Store<C>) -> Self {
        Self {
            inner: Arc::new(Inner {
                store: RwLock::new(store),
                hits: AtomicU64::new(0),
                misses: AtomicU64::new(0),
            }),
        }
    }

    /// Returns a copy of the value stored under `key`, or `None` if the key is
    /// missing or expired. See [`Store::get`].
    ///
    /// Counts as a [hit](Self::hits) if a value is returned and a
    /// [miss](Self::misses) otherwise.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let value = self.read().get(key);
        let counter = if value.is_some() { &self.inner.hits } else { &self.inner.misses };
        counter.fetch_add(1, Ordering::Relaxed);
        value
    }

    /// Stores `value` under `key` with no expiry. See [`Store::set`].
    pub fn set(&self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.write().set(key, value);
    }

    /// Stores `value` under `key`, expiring `ttl` after now. See
    /// [`Store::set_with_ttl`].
    pub fn set_with_ttl(&self, key: impl Into<String>, value: impl Into<Vec<u8>>, ttl: Duration) {
        self.write().set_with_ttl(key, value, ttl);
    }

    /// Removes `key`, returning `true` if a live value was removed. See
    /// [`Store::delete`].
    #[allow(
        clippy::must_use_candidate,
        reason = "callers may delete without caring whether the key existed, as with `Store::delete`"
    )]
    pub fn delete(&self, key: &str) -> bool {
        self.write().delete(key)
    }

    /// Applies every change in `batch`, in order, or none of them. See
    /// [`Store::apply`].
    ///
    /// Other threads never observe a partially applied batch.
    ///
    /// # Errors
    ///
    /// Returns [`ApplyError`] if a remove targets a key with no live value;
    /// the store is then left unchanged.
    pub fn apply(&self, batch: Batch) -> Result<(), ApplyError> {
        self.write().apply(batch)
    }

    /// Returns the number of live keys. See [`Store::len`].
    #[must_use]
    pub fn len(&self) -> usize {
        self.read().len()
    }

    /// Returns `true` if there are no live keys. See [`Store::is_empty`].
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.read().is_empty()
    }

    /// Frees the memory held by expired entries. See
    /// [`Store::purge_expired`].
    pub fn purge_expired(&self) {
        self.write().purge_expired();
    }

    /// Writes a snapshot of all live keys to `path`. See [`Store::save`].
    ///
    /// The snapshot is taken under a read lock, but the file is written after
    /// the lock is released, so slow disks do not block other threads.
    ///
    /// # Errors
    ///
    /// Returns [`SaveError`] if the file cannot be written.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), SaveError> {
        let data = self.read().encode();
        persist::write_atomic(path.as_ref(), &data)
    }

    /// Returns how many [`get`](Self::get) calls, across all clones, found a
    /// live value.
    #[must_use]
    pub fn hits(&self) -> u64 {
        self.inner.hits.load(Ordering::Relaxed)
    }

    /// Returns how many [`get`](Self::get) calls, across all clones, found no
    /// live value (the key was missing or expired).
    #[must_use]
    pub fn misses(&self) -> u64 {
        self.inner.misses.load(Ordering::Relaxed)
    }

    // Every `Store` method leaves the store consistent even if it panics
    // part-way (the only panics possible come from the user's clock, which is
    // read before anything is changed, or from allocation failure). A
    // poisoned lock therefore guards valid data, so we recover rather than
    // make every later call on every thread panic.

    fn read(&self) -> RwLockReadGuard<'_, Store<C>> {
        self.inner.store.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, Store<C>> {
        self.inner.store.write().unwrap_or_else(PoisonError::into_inner)
    }
}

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
    use super::*;
    use crate::clock::{ManualClock, SystemClock};
    use std::sync::Barrier;
    use std::sync::atomic::AtomicBool;
    use std::thread;

    fn shared() -> (ManualClock, SharedStore<ManualClock>) {
        let clock = ManualClock::new();
        (clock.clone(), SharedStore::new(Store::new(clock)))
    }

    #[test]
    fn wraps_existing_store_contents() {
        let mut store = Store::new(ManualClock::new());
        store.set("a", b"1".to_vec());
        let s = SharedStore::new(store);
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn methods_match_store_semantics() {
        let (clock, s) = shared();
        assert!(s.is_empty());
        s.set("a", b"1".to_vec());
        s.set_with_ttl("t", b"2".to_vec(), Duration::from_millis(10));
        assert_eq!(s.len(), 2);
        clock.advance_millis(10);
        assert_eq!(s.get("t"), None);
        assert_eq!(s.len(), 1);
        assert!(!s.delete("t"));
        assert!(s.delete("a"));
        assert!(s.is_empty());
    }

    #[test]
    fn hits_and_misses_count_get_outcomes() {
        let (clock, s) = shared();
        assert_eq!((s.hits(), s.misses()), (0, 0));
        s.set("a", b"1".to_vec());
        s.set_with_ttl("t", b"2".to_vec(), Duration::from_millis(10));
        let _ = s.get("a");
        let _ = s.get("a");
        let _ = s.get("t");
        let _ = s.get("missing");
        assert_eq!((s.hits(), s.misses()), (3, 1));
        clock.advance_millis(10);
        let _ = s.get("t"); // expired counts as a miss
        assert_eq!((s.hits(), s.misses()), (3, 2));
    }

    #[test]
    fn only_get_affects_counters() {
        let (_, s) = shared();
        s.set("a", b"1".to_vec());
        let _ = s.len();
        let _ = s.delete("a");
        let mut batch = Batch::new();
        batch.put("b", b"2".to_vec());
        s.apply(batch).unwrap();
        assert_eq!((s.hits(), s.misses()), (0, 0));
    }

    #[test]
    fn clones_share_data_and_counters() {
        let (_, a) = shared();
        let b = a.clone();
        a.set("k", b"v".to_vec());
        assert_eq!(b.get("k"), Some(b"v".to_vec()));
        let _ = a.get("nope");
        assert_eq!((a.hits(), a.misses()), (1, 1));
        assert_eq!((b.hits(), b.misses()), (1, 1));
    }

    #[test]
    fn apply_success_and_failure() {
        let (_, s) = shared();
        s.set("a", b"1".to_vec());
        let mut ok = Batch::new();
        ok.remove("a");
        ok.put("b", b"2".to_vec());
        s.apply(ok).unwrap();
        assert_eq!(s.get("a"), None);
        assert_eq!(s.get("b"), Some(b"2".to_vec()));

        let mut bad = Batch::new();
        bad.put("c", b"3".to_vec());
        bad.remove("a");
        let err = s.apply(bad).unwrap_err();
        assert_eq!(err.key(), "a");
        assert_eq!(s.get("c"), None);
    }

    #[test]
    fn counters_are_exact_under_concurrency() {
        const THREADS: u64 = 8;
        const GETS: u64 = 2_000;
        let (_, s) = shared();
        s.set("present", b"1".to_vec());
        let barrier = Arc::new(Barrier::new(usize::try_from(THREADS).unwrap()));
        let handles: Vec<_> = (0..THREADS)
            .map(|t| {
                let s = s.clone();
                let barrier = Arc::clone(&barrier);
                thread::spawn(move || {
                    barrier.wait();
                    for i in 0..GETS {
                        let key = if (t + i) % 2 == 0 { "present" } else { "absent" };
                        let _ = s.get(key);
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(s.hits() + s.misses(), THREADS * GETS);
        assert_eq!(s.hits(), THREADS * GETS / 2);
    }

    #[test]
    fn concurrent_writers_lose_no_updates() {
        const THREADS: usize = 8;
        const KEYS: usize = 250;
        let (_, s) = shared();
        let handles: Vec<_> = (0..THREADS)
            .map(|t| {
                let s = s.clone();
                thread::spawn(move || {
                    for i in 0..KEYS {
                        s.set(format!("{t}-{i}"), vec![u8::try_from(t).unwrap()]);
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(s.len(), THREADS * KEYS);
    }

    #[test]
    fn readers_never_see_a_partial_batch() {
        // A writer repeatedly moves a token between two keys in one batch;
        // readers must always see exactly one of them.
        let (_, s) = shared();
        s.set("left", b"token".to_vec());
        let stop = Arc::new(AtomicBool::new(false));

        let writer = {
            let s = s.clone();
            let stop = Arc::clone(&stop);
            thread::spawn(move || {
                let mut at_left = true;
                for _ in 0..2_000 {
                    let (from, to) = if at_left { ("left", "right") } else { ("right", "left") };
                    let mut batch = Batch::new();
                    batch.remove(from);
                    batch.put(to, b"token".to_vec());
                    s.apply(batch).unwrap();
                    at_left = !at_left;
                }
                stop.store(true, Ordering::Relaxed);
            })
        };
        let readers: Vec<_> = (0..4)
            .map(|_| {
                let s = s.clone();
                let stop = Arc::clone(&stop);
                thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        // `len` reads both keys under one lock acquisition.
                        assert_eq!(s.len(), 1, "saw a partially applied batch");
                    }
                })
            })
            .collect();
        writer.join().unwrap();
        for r in readers {
            r.join().unwrap();
        }
    }

    /// A clock that panics on demand, to poison the lock.
    struct PanickyClock(Arc<AtomicBool>);

    impl Clock for PanickyClock {
        fn now_millis(&self) -> u64 {
            assert!(!self.0.load(Ordering::SeqCst), "clock failure");
            0
        }
    }

    #[test]
    fn keeps_working_after_a_panic_while_writing() {
        let fail = Arc::new(AtomicBool::new(false));
        let s = SharedStore::new(Store::new(PanickyClock(Arc::clone(&fail))));
        s.set("a", b"1".to_vec());

        fail.store(true, Ordering::SeqCst);
        let s2 = s.clone();
        let result =
            thread::spawn(move || s2.set_with_ttl("b", b"2".to_vec(), Duration::from_secs(1)))
                .join();
        assert!(result.is_err(), "the clock should have panicked");
        assert!(s.inner.store.is_poisoned());

        fail.store(false, Ordering::SeqCst);
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.get("b"), None);
        s.set("c", b"3".to_vec());
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn save_snapshot_can_be_loaded() {
        let path = std::env::temp_dir().join(format!("kvlite-shared-{}.kv", std::process::id()));
        let (_, s) = shared();
        s.set("k", b"v".to_vec());
        s.save(&path).unwrap();
        let loaded = Store::load(&path, ManualClock::new());
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.unwrap().get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn purge_expired_through_handle() {
        let (clock, s) = shared();
        s.set_with_ttl("t", b"1".to_vec(), Duration::from_millis(1));
        clock.advance_millis(1);
        s.purge_expired();
        assert_eq!(s.read().len(), 0);
    }

    #[test]
    fn debug_shows_counters_not_contents() {
        let (_, s) = shared();
        s.set("secret", b"secret".to_vec());
        let _ = s.get("secret");
        let out = format!("{s:?}");
        assert!(!out.contains("secret"), "{out}");
        assert!(out.contains("hits: 1"), "{out}");
    }

    #[test]
    fn is_send_sync_and_clone_without_clone_clock() {
        fn assert_traits<T: Send + Sync + Clone + 'static>() {}
        assert_traits::<SharedStore<SystemClock>>();
        assert_traits::<SharedStore<PanickyClock>>(); // PanickyClock is not Clone
    }
}
