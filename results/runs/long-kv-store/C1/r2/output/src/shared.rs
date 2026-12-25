//! A thread-safe handle to a [`Store`].

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::batch::{ApplyError, Batch};
use crate::clock::Clock;
use crate::store::Store;

/// A [`Store`] that many threads can use at once.
///
/// Cloning a `SharedStore` is cheap and yields another handle to the same
/// store and the same hit and miss counters, so each thread can own a clone.
/// Alternatively, share one handle by reference or in an [`Arc`].
///
/// Reads run concurrently with each other; writes take exclusive access, so
/// each [`set`](Self::set) and [`apply`](Self::apply) is atomic with respect
/// to every other operation.
#[derive(Debug)]
pub struct SharedStore<C: Clock> {
    inner: Arc<Inner<C>>,
}

#[derive(Debug)]
struct Inner<C: Clock> {
    store: RwLock<Store<C>>,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl<C: Clock> Clone for SharedStore<C> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<C: Clock> SharedStore<C> {
    /// Wraps `store` for use from multiple threads, with both counters at
    /// zero.
    pub fn new(store: Store<C>) -> Self {
        Self {
            inner: Arc::new(Inner {
                store: RwLock::new(store),
                hits: AtomicU64::new(0),
                misses: AtomicU64::new(0),
            }),
        }
    }

    /// Returns a copy of the value stored under `key`, as [`Store::get`]
    /// does, and counts the call as a hit or a miss.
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

    /// Stores `value` under `key` with no expiry, as [`Store::set`] does.
    pub fn set(&self, key: impl Into<String>, value: Vec<u8>) {
        self.write().set(key, value);
    }

    /// Applies every change in `batch`, or none of them, as [`Store::apply`]
    /// does. No other thread observes a partially applied batch.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Store::apply`], leaving the store
    /// unchanged.
    pub fn apply(&self, batch: Batch) -> Result<(), ApplyError> {
        self.write().apply(batch)
    }

    /// Returns the number of [`get`](Self::get) calls, across all handles,
    /// that found a live value.
    ///
    /// The count is updated after the lookup completes, so it may briefly
    /// lag behind calls running on other threads. Reading `hits` and
    /// [`misses`](Self::misses) separately does not give a consistent
    /// snapshot of both.
    pub fn hits(&self) -> u64 {
        self.inner.hits.load(Ordering::Relaxed)
    }

    /// Returns the number of [`get`](Self::get) calls, across all handles,
    /// that found no live value. See [`hits`](Self::hits) for consistency.
    pub fn misses(&self) -> u64 {
        self.inner.misses.load(Ordering::Relaxed)
    }

    // A thread can only poison the lock by panicking while it holds it, and
    // the only code that can panic there is the user's `Clock`. Every `Store`
    // method reads the clock before modifying anything, so the store is
    // still consistent and the remaining threads can keep using it.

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

#[cfg(test)]
mod tests {
    use std::sync::Barrier;
    use std::sync::atomic::AtomicBool;
    use std::thread;
    use std::time::Duration;

    use super::*;
    use crate::clock::ManualClock;

    fn new_shared() -> (SharedStore<ManualClock>, ManualClock) {
        let clock = ManualClock::new();
        (SharedStore::new(Store::new(clock.clone())), clock)
    }

    fn put(key: &str, value: &[u8]) -> Batch {
        let mut batch = Batch::new();
        batch.put(key, value.to_vec());
        batch
    }

    #[test]
    fn get_and_set_behave_like_store() {
        let (shared, _) = new_shared();
        assert_eq!(shared.get("k"), None);
        shared.set("k", b"v".to_vec());
        assert_eq!(shared.get("k"), Some(b"v".to_vec()));
        shared.set(String::from("k"), b"v2".to_vec());
        assert_eq!(shared.get("k"), Some(b"v2".to_vec()));
    }

    #[test]
    fn wraps_existing_store_contents() {
        let clock = ManualClock::new();
        let mut store = Store::new(clock.clone());
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        let shared = SharedStore::new(store);
        assert_eq!(shared.get("k"), Some(b"v".to_vec()));
        clock.advance_millis(10);
        assert_eq!(shared.get("k"), None);
    }

    #[test]
    fn apply_behaves_like_store() {
        let (shared, _) = new_shared();
        shared.set("a", b"1".to_vec());
        let mut batch = Batch::new();
        batch.remove("a");
        batch.put("b", b"2".to_vec());
        shared.apply(batch).unwrap();
        assert_eq!(shared.get("a"), None);
        assert_eq!(shared.get("b"), Some(b"2".to_vec()));
    }

    #[test]
    fn failed_apply_reports_key_and_changes_nothing() {
        let (shared, _) = new_shared();
        shared.set("a", b"1".to_vec());
        let mut batch = Batch::new();
        batch.put("a", b"changed".to_vec());
        batch.remove("missing");
        assert_eq!(
            shared.apply(batch),
            Err(ApplyError::KeyNotFound {
                key: "missing".to_string(),
                index: 1
            })
        );
        assert_eq!(shared.get("a"), Some(b"1".to_vec()));
    }

    #[test]
    fn counts_hits_and_misses() {
        let (shared, _) = new_shared();
        assert_eq!((shared.hits(), shared.misses()), (0, 0));
        shared.get("k");
        assert_eq!((shared.hits(), shared.misses()), (0, 1));
        shared.apply(put("k", b"v")).unwrap();
        shared.get("k");
        shared.get("k");
        assert_eq!((shared.hits(), shared.misses()), (2, 1));
        shared.set("t", b"v".to_vec());
        shared.get("t");
        assert_eq!((shared.hits(), shared.misses()), (3, 1));
    }

    #[test]
    fn expired_value_counts_as_miss() {
        let clock = ManualClock::new();
        let mut store = Store::new(clock.clone());
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        let shared = SharedStore::new(store);
        clock.advance_millis(10);
        assert_eq!(shared.get("k"), None);
        assert_eq!((shared.hits(), shared.misses()), (0, 1));
    }

    #[test]
    fn writes_and_failed_applies_do_not_count() {
        let (shared, _) = new_shared();
        shared.set("k", b"v".to_vec());
        shared.apply(put("j", b"v")).unwrap();
        let mut failing = Batch::new();
        failing.remove("missing");
        assert!(shared.apply(failing).is_err());
        assert_eq!((shared.hits(), shared.misses()), (0, 0));
    }

    #[test]
    fn clones_share_data_and_counters() {
        let (shared, _) = new_shared();
        let other = shared.clone();
        other.set("k", b"v".to_vec());
        assert_eq!(shared.get("k"), Some(b"v".to_vec()));
        assert_eq!(other.get("missing"), None);
        assert_eq!((shared.hits(), shared.misses()), (1, 1));
        assert_eq!((other.hits(), other.misses()), (1, 1));
    }

    #[test]
    fn is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<SharedStore<ManualClock>>();
        assert_send_sync::<SharedStore<crate::clock::SystemClock>>();
    }

    #[test]
    fn concurrent_gets_and_sets_count_every_get() {
        const THREADS: usize = 8;
        const OPS: usize = 1_000;
        let (shared, _) = new_shared();
        let barrier = Barrier::new(THREADS);
        thread::scope(|scope| {
            for t in 0..THREADS {
                let (shared, barrier) = (shared.clone(), &barrier);
                scope.spawn(move || {
                    barrier.wait();
                    for i in 0..OPS {
                        let key = format!("{t}-{i}");
                        shared.set(key.as_str(), vec![t as u8]);
                        assert_eq!(shared.get(&key), Some(vec![t as u8]));
                        assert_eq!(shared.get(&format!("missing-{t}-{i}")), None);
                    }
                });
            }
        });
        assert_eq!(shared.hits(), (THREADS * OPS) as u64);
        assert_eq!(shared.misses(), (THREADS * OPS) as u64);
    }

    #[test]
    fn concurrent_batches_are_atomic() {
        // A single token moves between two keys. Each move removes it from
        // one key and puts it in the other, so if batches were not atomic,
        // concurrent moves could duplicate or lose the token.
        const THREADS: usize = 8;
        const MOVES: usize = 2_000;
        let (shared, _) = new_shared();
        shared.set("left", b"token".to_vec());
        let successes = AtomicU64::new(0);
        let barrier = Barrier::new(THREADS + 1);
        thread::scope(|scope| {
            for t in 0..THREADS {
                let (shared, barrier, successes) = (&shared, &barrier, &successes);
                scope.spawn(move || {
                    barrier.wait();
                    for i in 0..MOVES {
                        let (from, to) = if (t + i) % 2 == 0 {
                            ("left", "right")
                        } else {
                            ("right", "left")
                        };
                        let mut batch = Batch::new();
                        batch.remove(from);
                        batch.put(to, b"token".to_vec());
                        if shared.apply(batch).is_ok() {
                            successes.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                });
            }
            // Reads running alongside the moves only ever see the whole value.
            let (shared, barrier) = (&shared, &barrier);
            scope.spawn(move || {
                barrier.wait();
                for _ in 0..MOVES {
                    for key in ["left", "right"] {
                        if let Some(value) = shared.get(key) {
                            assert_eq!(value, b"token");
                        }
                    }
                }
            });
        });
        let left = shared.get("left").is_some();
        let right = shared.get("right").is_some();
        assert!(
            left != right,
            "token duplicated or lost: left={left} right={right}"
        );
        assert!(successes.load(Ordering::Relaxed) > 0);
    }

    /// A clock that panics on demand, to poison the lock.
    #[derive(Debug, Clone, Default)]
    struct PanickingClock {
        panic: Arc<AtomicBool>,
    }

    impl Clock for PanickingClock {
        fn now_millis(&self) -> u64 {
            assert!(!self.panic.load(Ordering::SeqCst), "clock failure");
            0
        }
    }

    #[test]
    fn store_remains_usable_after_a_panic_while_writing() {
        let clock = PanickingClock::default();
        let shared = SharedStore::new(Store::new(clock.clone()));
        shared.set("k", b"v".to_vec());

        clock.panic.store(true, Ordering::SeqCst);
        let result = thread::scope(|scope| {
            scope
                .spawn(|| {
                    let mut batch = Batch::new();
                    batch.remove("k");
                    shared.apply(batch)
                })
                .join()
        });
        assert!(result.is_err(), "apply should have panicked");
        assert!(shared.inner.store.is_poisoned());

        clock.panic.store(false, Ordering::SeqCst);
        assert_eq!(shared.get("k"), Some(b"v".to_vec()));
        shared.set("k", b"v2".to_vec());
        assert_eq!(shared.get("k"), Some(b"v2".to_vec()));
    }
}
