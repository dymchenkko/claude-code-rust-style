//! A thread-safe handle to a [`Store`].

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::batch::{ApplyError, Batch};
use crate::clock::Clock;
use crate::store::Store;

/// A [`Store`] that many threads can use at once.
///
/// Cloning a `SharedStore` is cheap and gives another handle to the *same*
/// store and counters, so each thread can own a clone. (Wrapping it in an
/// `Arc` works too.)
///
/// Reads run in parallel with each other; writes take exclusive access for
/// as long as the change takes. An [`apply`](Self::apply) is a single write,
/// so no reader ever sees half of a batch.
///
/// If a thread panics while using the store, other threads carry on using
/// it rather than panicking in turn. This is safe because no store operation
/// can leave the data half-changed: a batch is fully checked before anything
/// is modified.
pub struct SharedStore<C: Clock> {
    inner: Arc<Inner<C>>,
}

struct Inner<C: Clock> {
    store: RwLock<Store<C>>,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl<C: Clock> SharedStore<C> {
    /// Wraps `store` for shared use. The hit and miss counters start at 0.
    pub fn new(store: Store<C>) -> Self {
        Self {
            inner: Arc::new(Inner {
                store: RwLock::new(store),
                hits: AtomicU64::new(0),
                misses: AtomicU64::new(0),
            }),
        }
    }

    /// Same as [`Store::get`], and also counts a hit or a miss.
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

    /// Same as [`Store::set`].
    pub fn set(&self, key: impl Into<String>, value: Vec<u8>) {
        // Convert outside the lock so the caller's allocation doesn't
        // lengthen the time others wait.
        let key = key.into();
        self.write().set(key, value);
    }

    /// Same as [`Store::apply`]: all of the batch or none of it, atomically
    /// with respect to every other thread.
    pub fn apply(&self, batch: Batch) -> Result<(), ApplyError> {
        self.write().apply(batch)
    }

    /// Number of [`get`](Self::get) calls that returned a value.
    pub fn hits(&self) -> u64 {
        self.inner.hits.load(Ordering::Relaxed)
    }

    /// Number of [`get`](Self::get) calls that returned `None`.
    ///
    /// `hits()` and `misses()` are read separately, so while other threads
    /// are calling `get` the pair is not a single snapshot. Each count on its
    /// own is exact.
    pub fn misses(&self) -> u64 {
        self.inner.misses.load(Ordering::Relaxed)
    }

    fn read(&self) -> RwLockReadGuard<'_, Store<C>> {
        self.inner
            .store
            .read()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, Store<C>> {
        self.inner
            .store
            .write()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl<C: Clock> Clone for SharedStore<C> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<C: Clock> fmt::Debug for SharedStore<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Deliberately doesn't lock or print contents: Debug output should
        // never block or leak stored values into logs.
        f.debug_struct("SharedStore")
            .field("hits", &self.hits())
            .field("misses", &self.misses())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{ManualClock, SystemClock};
    use std::sync::Barrier;
    use std::thread;
    use std::time::Duration;

    fn shared() -> (SharedStore<ManualClock>, ManualClock) {
        let clock = ManualClock::new();
        (SharedStore::new(Store::new(clock.clone())), clock)
    }

    #[test]
    fn is_send_sync_and_static() {
        fn check<T: Send + Sync + 'static>() {}
        check::<SharedStore<SystemClock>>();
        check::<SharedStore<ManualClock>>();
    }

    #[test]
    fn get_set_apply_behave_like_store() {
        let (s, _) = shared();
        s.set("a", b"1".to_vec());
        assert_eq!(s.get("a"), Some(b"1".to_vec()));

        let mut b = Batch::new();
        b.put("b", b"2".to_vec()).remove("a");
        s.apply(b).unwrap();
        assert_eq!(s.get("a"), None);
        assert_eq!(s.get("b"), Some(b"2".to_vec()));

        let mut b = Batch::new();
        b.put("c", b"3".to_vec()).remove("missing");
        assert_eq!(
            s.apply(b),
            Err(ApplyError::KeyNotFound {
                key: "missing".into(),
                index: 1
            })
        );
        assert_eq!(s.get("c"), None);
    }

    #[test]
    fn wraps_existing_store_contents_and_clock() {
        let clock = ManualClock::new();
        let mut store = Store::new(clock.clone());
        store.set("plain", b"p".to_vec());
        store.set_with_ttl("ttl", b"t".to_vec(), Duration::from_secs(1));
        let s = SharedStore::new(store);
        assert_eq!(s.get("plain"), Some(b"p".to_vec()));
        assert_eq!(s.get("ttl"), Some(b"t".to_vec()));
        clock.advance_millis(1_000);
        assert_eq!(s.get("ttl"), None);
    }

    #[test]
    fn counts_hits_and_misses() {
        let (s, clock) = shared();
        assert_eq!((s.hits(), s.misses()), (0, 0));
        s.get("nope");
        s.set("k", b"v".to_vec());
        s.get("k");
        s.get("k");
        assert_eq!((s.hits(), s.misses()), (2, 1));

        // An expired key is a miss; set/apply don't touch the counters.
        let mut store = Store::new(clock.clone());
        store.set_with_ttl("t", vec![], Duration::from_secs(1));
        let s = SharedStore::new(store);
        clock.advance_millis(1_000);
        s.set("x", vec![]);
        s.apply(Batch::new()).unwrap();
        assert_eq!(s.get("t"), None);
        assert_eq!((s.hits(), s.misses()), (0, 1));
    }

    #[test]
    fn clones_share_data_and_counters() {
        let (a, _) = shared();
        let b = a.clone();
        a.set("k", b"v".to_vec());
        assert_eq!(b.get("k"), Some(b"v".to_vec()));
        a.get("missing");
        assert_eq!((a.hits(), a.misses()), (1, 1));
        assert_eq!((b.hits(), b.misses()), (1, 1));
    }

    #[test]
    fn concurrent_writers_and_readers_lose_nothing() {
        const THREADS: usize = 8;
        const OPS: usize = 500;
        let (s, _) = shared();
        let start = Barrier::new(THREADS * 2);

        thread::scope(|scope| {
            for t in 0..THREADS {
                let (s, start) = (s.clone(), &start);
                scope.spawn(move || {
                    start.wait();
                    for i in 0..OPS {
                        s.set(format!("{t}/{i}"), vec![t as u8]);
                    }
                });
            }
            for t in 0..THREADS {
                let (s, start) = (s.clone(), &start);
                scope.spawn(move || {
                    start.wait();
                    for i in 0..OPS {
                        if let Some(v) = s.get(&format!("{t}/{i}")) {
                            assert_eq!(v, vec![t as u8]);
                        }
                    }
                });
            }
        });

        assert_eq!(s.read().len(), THREADS * OPS);
        assert_eq!(s.hits() + s.misses(), (THREADS * OPS) as u64);
    }

    #[test]
    fn counters_are_exact_under_contention() {
        const THREADS: u64 = 8;
        const GETS: u64 = 2_000;
        let (s, _) = shared();
        s.set("present", vec![]);
        thread::scope(|scope| {
            for _ in 0..THREADS {
                let s = &s;
                scope.spawn(move || {
                    for i in 0..GETS {
                        s.get(if i % 4 == 0 { "absent" } else { "present" });
                    }
                });
            }
        });
        assert_eq!(s.misses(), THREADS * GETS / 4);
        assert_eq!(s.hits(), THREADS * GETS * 3 / 4);
    }

    #[test]
    fn readers_never_see_half_a_batch() {
        // Each batch moves a token: "a" and "b" always hold the same
        // generation number. A reader looking at both keys under one lock
        // must never see them differ.
        let (s, _) = shared();
        s.set("a", 0u64.to_le_bytes().to_vec());
        s.set("b", 0u64.to_le_bytes().to_vec());
        let done = std::sync::atomic::AtomicBool::new(false);

        thread::scope(|scope| {
            for _ in 0..4 {
                let (s, done) = (&s, &done);
                scope.spawn(move || {
                    while !done.load(Ordering::Relaxed) {
                        let store = s.read();
                        assert_eq!(store.get("a"), store.get("b"));
                    }
                });
            }
            for g in 1..=2_000u64 {
                let v = g.to_le_bytes().to_vec();
                let mut b = Batch::new();
                b.put("a", v.clone()).put("b", v);
                s.apply(b).unwrap();
            }
            done.store(true, Ordering::Relaxed);
        });
    }

    #[test]
    fn failed_batches_under_contention_change_nothing() {
        let (s, _) = shared();
        s.set("counter", vec![0]);
        thread::scope(|scope| {
            for _ in 0..8 {
                let s = &s;
                scope.spawn(move || {
                    for _ in 0..200 {
                        let mut b = Batch::new();
                        b.put("counter", vec![1]).remove("never-exists");
                        assert!(s.apply(b).is_err());
                    }
                });
            }
        });
        assert_eq!(s.get("counter"), Some(vec![0]));
    }

    #[test]
    fn survives_a_panicking_thread() {
        let (s, _) = shared();
        s.set("k", b"v".to_vec());
        let s2 = s.clone();
        let result = thread::spawn(move || {
            let _guard = s2.write();
            panic!("handler crashed while holding the lock");
        })
        .join();
        assert!(result.is_err());
        assert!(s.inner.store.is_poisoned());

        // Still fully usable from other threads.
        assert_eq!(s.get("k"), Some(b"v".to_vec()));
        s.set("k2", b"v2".to_vec());
        s.apply(Batch::new()).unwrap();
        assert_eq!(s.get("k2"), Some(b"v2".to_vec()));
    }

    #[test]
    fn debug_does_not_print_contents() {
        let (s, _) = shared();
        s.set("secret-key", b"secret-value".to_vec());
        let out = format!("{s:?}");
        assert!(!out.contains("secret"), "{out}");
        assert!(out.contains("hits"), "{out}");
    }
}
