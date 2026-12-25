//! A thread-safe wrapper around [`Store`].

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::clock::Clock;
use crate::{ApplyError, Batch, Store};

/// A [`Store`] that can be used from many threads at once.
///
/// Reads run concurrently with each other; writes take exclusive access, so
/// each [`SharedStore::apply`] is atomic with respect to every other
/// operation. To share one store between threads, wrap it in an
/// [`Arc`](std::sync::Arc) or borrow it from scoped threads.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use std::thread;
///
/// use kvlite::clock::SystemClock;
/// use kvlite::{SharedStore, Store};
///
/// let store = Arc::new(SharedStore::new(Store::new(SystemClock)));
/// let writer = {
///     let store = Arc::clone(&store);
///     thread::spawn(move || store.set("greeting", b"hello".to_vec()))
/// };
/// writer.join().unwrap();
///
/// assert_eq!(store.get("greeting"), Some(b"hello".to_vec()));
/// assert_eq!(store.hits(), 1);
/// ```
#[derive(Debug)]
pub struct SharedStore<C: Clock> {
    store: RwLock<Store<C>>,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl<C: Clock> SharedStore<C> {
    /// Wraps `store` for shared use. Hit and miss counts start at zero.
    pub fn new(store: Store<C>) -> Self {
        Self {
            store: RwLock::new(store),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        }
    }

    /// Returns a copy of the live value under `key`, like [`Store::get`], and
    /// records the call as a hit or a miss.
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let value = self.read().get(key);
        let counter = if value.is_some() {
            &self.hits
        } else {
            &self.misses
        };
        counter.fetch_add(1, Ordering::Relaxed);
        value
    }

    /// Stores `value` under `key` with no expiry, like [`Store::set`].
    pub fn set(&self, key: impl Into<String>, value: Vec<u8>) {
        self.write().set(key, value);
    }

    /// Applies every change in `batch` or none of them, like [`Store::apply`].
    ///
    /// No other thread observes the store partway through the batch.
    ///
    /// # Errors
    ///
    /// Returns [`ApplyError::MissingKey`] if a removal names a key with no
    /// live value at that point in the batch. The store is then unchanged.
    pub fn apply(&self, batch: Batch) -> Result<(), ApplyError> {
        self.write().apply(batch)
    }

    /// Returns the number of [`SharedStore::get`] calls that found a value.
    pub fn hits(&self) -> u64 {
        self.hits.load(Ordering::Relaxed)
    }

    /// Returns the number of [`SharedStore::get`] calls that found no value.
    pub fn misses(&self) -> u64 {
        self.misses.load(Ordering::Relaxed)
    }

    // A panic while the lock is held can only come from the clock, which
    // every `Store` method reads before changing anything, so the store is
    // always consistent and poisoning can be safely ignored.

    fn read(&self) -> RwLockReadGuard<'_, Store<C>> {
        self.store.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, Store<C>> {
        self.store.write().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{self, AssertUnwindSafe};
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::Duration;

    use super::*;
    use crate::clock::{ManualClock, SystemClock};

    fn new_shared() -> (ManualClock, SharedStore<ManualClock>) {
        let clock = ManualClock::new();
        let shared = SharedStore::new(Store::new(clock.clone()));
        (clock, shared)
    }

    #[test]
    fn is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<SharedStore<SystemClock>>();
        assert_send_sync::<SharedStore<ManualClock>>();
    }

    #[test]
    fn set_then_get() {
        let (_, shared) = new_shared();
        shared.set("k", b"v".to_vec());
        shared.set(String::from("k2"), b"v2".to_vec());
        assert_eq!(shared.get("k"), Some(b"v".to_vec()));
        assert_eq!(shared.get("k2"), Some(b"v2".to_vec()));
    }

    #[test]
    fn wraps_existing_store_contents() {
        let clock = ManualClock::new();
        let mut store = Store::new(clock.clone());
        store.set("existing", b"v".to_vec());
        store.set_with_ttl("ttl", b"t".to_vec(), Duration::from_millis(10));
        let shared = SharedStore::new(store);

        assert_eq!(shared.get("existing"), Some(b"v".to_vec()));
        assert_eq!(shared.get("ttl"), Some(b"t".to_vec()));
        clock.advance_millis(10);
        assert_eq!(shared.get("ttl"), None);
    }

    #[test]
    fn counters_start_at_zero() {
        let (_, shared) = new_shared();
        assert_eq!((shared.hits(), shared.misses()), (0, 0));
    }

    #[test]
    fn get_counts_hits_and_misses() {
        let (_, shared) = new_shared();
        shared.set("k", b"v".to_vec());
        shared.get("k");
        shared.get("k");
        shared.get("missing");
        assert_eq!((shared.hits(), shared.misses()), (2, 1));
    }

    #[test]
    fn expired_value_counts_as_miss() {
        let clock = ManualClock::new();
        let mut store = Store::new(clock.clone());
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        let shared = SharedStore::new(store);
        assert!(shared.get("k").is_some());
        clock.advance_millis(10);
        assert!(shared.get("k").is_none());
        assert_eq!((shared.hits(), shared.misses()), (1, 1));
    }

    #[test]
    fn only_get_is_counted() {
        let (_, shared) = new_shared();
        shared.set("k", b"v".to_vec());
        let mut batch = Batch::new();
        batch.remove("missing");
        let _ = shared.apply(batch);
        let mut batch = Batch::new();
        batch.remove("k");
        shared.apply(batch).unwrap();
        assert_eq!((shared.hits(), shared.misses()), (0, 0));
    }

    #[test]
    fn empty_value_counts_as_hit() {
        let (_, shared) = new_shared();
        shared.set("k", Vec::new());
        assert_eq!(shared.get("k"), Some(Vec::new()));
        assert_eq!((shared.hits(), shared.misses()), (1, 0));
    }

    #[test]
    fn apply_success_and_failure() {
        let (_, shared) = new_shared();
        shared.set("a", b"1".to_vec());

        let mut batch = Batch::new();
        batch.remove("a");
        batch.put("b", b"2".to_vec());
        assert_eq!(shared.apply(batch), Ok(()));

        let mut batch = Batch::new();
        batch.put("c", b"3".to_vec());
        batch.remove("a");
        assert_eq!(
            shared.apply(batch),
            Err(ApplyError::MissingKey {
                key: "a".to_owned(),
                index: 1
            })
        );

        assert_eq!(shared.get("a"), None);
        assert_eq!(shared.get("b"), Some(b"2".to_vec()));
        assert_eq!(shared.get("c"), None, "failed batch must not be applied");
    }

    #[test]
    fn concurrent_gets_are_all_counted() {
        const THREADS: u64 = 8;
        const GETS_PER_THREAD: u64 = 10_000;
        let (_, shared) = new_shared();
        shared.set("present", b"v".to_vec());

        thread::scope(|scope| {
            for _ in 0..THREADS {
                scope.spawn(|| {
                    for i in 0..GETS_PER_THREAD {
                        let key = if i % 4 == 0 { "absent" } else { "present" };
                        shared.get(key);
                    }
                });
            }
        });

        let total = THREADS * GETS_PER_THREAD;
        assert_eq!(shared.misses(), total / 4);
        assert_eq!(shared.hits(), total - total / 4);
    }

    #[test]
    fn concurrent_sets_from_many_threads() {
        const THREADS: usize = 8;
        const KEYS_PER_THREAD: usize = 500;
        let (_, shared) = new_shared();

        thread::scope(|scope| {
            for t in 0..THREADS {
                let shared = &shared;
                scope.spawn(move || {
                    for i in 0..KEYS_PER_THREAD {
                        shared.set(format!("{t}:{i}"), vec![t as u8]);
                    }
                });
            }
        });

        for t in 0..THREADS {
            for i in 0..KEYS_PER_THREAD {
                assert_eq!(shared.get(&format!("{t}:{i}")), Some(vec![t as u8]));
            }
        }
    }

    #[test]
    fn exactly_one_racing_batch_claims_a_key() {
        const THREADS: usize = 16;
        let (_, shared) = new_shared();
        shared.set("slot", b"free".to_vec());
        let barrier = Barrier::new(THREADS);

        let results: Vec<_> = thread::scope(|scope| {
            let handles: Vec<_> = (0..THREADS)
                .map(|t| {
                    let (shared, barrier) = (&shared, &barrier);
                    scope.spawn(move || {
                        let mut batch = Batch::new();
                        batch.remove("slot");
                        batch.put("owner", t.to_string().into_bytes());
                        barrier.wait();
                        shared.apply(batch)
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });

        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        let winner = results.iter().position(Result::is_ok).unwrap();
        for result in results.iter().filter(|r| r.is_err()) {
            assert_eq!(
                result,
                &Err(ApplyError::MissingKey {
                    key: "slot".to_owned(),
                    index: 0
                })
            );
        }
        assert_eq!(shared.get("owner"), Some(winner.to_string().into_bytes()));
        assert_eq!(shared.get("slot"), None);
    }

    /// A clock that panics on demand, to poison the lock.
    #[derive(Debug, Default)]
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
    fn store_remains_usable_after_a_panic_while_locked() {
        let clock = PanickingClock::default();
        let panic_flag = Arc::clone(&clock.panic);
        let shared = SharedStore::new(Store::new(clock));
        shared.set("k", b"v".to_vec());

        panic_flag.store(true, Ordering::SeqCst);
        let mut batch = Batch::new();
        batch.put("other", b"x".to_vec());
        let result = panic::catch_unwind(AssertUnwindSafe(|| shared.apply(batch)));
        assert!(result.is_err());
        assert!(shared.store.is_poisoned());

        panic_flag.store(false, Ordering::SeqCst);
        assert_eq!(shared.get("k"), Some(b"v".to_vec()));
        assert_eq!(shared.get("other"), None);
        shared.set("k", b"v2".to_vec());
        assert_eq!(shared.get("k"), Some(b"v2".to_vec()));
    }
}
