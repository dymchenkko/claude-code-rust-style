//! A thread-safe wrapper around [`Store`].

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::batch::{ApplyError, Batch};
use crate::clock::Clock;
use crate::store::Store;

/// A [`Store`] that many threads can use at once.
///
/// Share it between threads by wrapping it in an [`Arc`](std::sync::Arc).
/// Reads run concurrently with each other; writes take exclusive access, so
/// each write, including a whole [`Batch`], is seen by other threads either
/// entirely or not at all.
///
/// A panic in another thread while it was using the store (for example, from
/// a misbehaving [`Clock`]) does not make the store unusable: no operation
/// changes the store until it can no longer fail, so the store is always
/// left in a consistent state.
#[derive(Debug)]
pub struct SharedStore<C: Clock> {
    store: RwLock<Store<C>>,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl<C: Clock> SharedStore<C> {
    /// Wraps `store` for use from multiple threads.
    pub fn new(store: Store<C>) -> Self {
        Self {
            store: RwLock::new(store),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        }
    }

    /// Returns a copy of the value stored under `key`, as [`Store::get`]
    /// does, and counts the call as a hit or a miss.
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

    /// Stores `value` under `key` with no expiry, as [`Store::set`] does.
    pub fn set(&self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.write().set(key, value);
    }

    /// Applies every change in `batch` in order, or none of them, as
    /// [`Store::apply`] does. Other threads never observe a partly applied
    /// batch.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Store::apply`], in which case the store is
    /// unchanged.
    pub fn apply(&self, batch: Batch) -> Result<(), ApplyError> {
        self.write().apply(batch)
    }

    /// Returns the number of [`get`](Self::get) calls that found a value.
    pub fn hits(&self) -> u64 {
        self.hits.load(Ordering::Relaxed)
    }

    /// Returns the number of [`get`](Self::get) calls that found no value.
    pub fn misses(&self) -> u64 {
        self.misses.load(Ordering::Relaxed)
    }

    // Poisoning is ignored because a panic can never leave the store in an
    // inconsistent state; see the type-level documentation.
    fn read(&self) -> RwLockReadGuard<'_, Store<C>> {
        self.store.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, Store<C>> {
        self.store.write().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::Duration;

    use super::*;
    use crate::clock::ManualClock;

    fn new_shared() -> (SharedStore<ManualClock>, ManualClock) {
        let clock = ManualClock::new();
        (SharedStore::new(Store::new(clock.clone())), clock)
    }

    #[test]
    fn shared_store_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<SharedStore<ManualClock>>();
        assert_send_sync::<SharedStore<crate::clock::SystemClock>>();
    }

    #[test]
    fn set_then_get_returns_value() {
        let (shared, _) = new_shared();
        shared.set("k", b"v".to_vec());
        assert_eq!(shared.get("k"), Some(b"v".to_vec()));
        assert_eq!(shared.get("missing"), None);
    }

    #[test]
    fn wraps_existing_store_contents_and_ttls() {
        let clock = ManualClock::new();
        let mut store = Store::new(clock.clone());
        store.set("forever", b"v".to_vec());
        store.set_with_ttl("ttl", b"v".to_vec(), Duration::from_millis(10));
        let shared = SharedStore::new(store);

        assert_eq!(shared.get("ttl"), Some(b"v".to_vec()));
        clock.advance_millis(10);
        assert_eq!(shared.get("ttl"), None);
        assert_eq!(shared.get("forever"), Some(b"v".to_vec()));
    }

    #[test]
    fn set_clears_existing_ttl() {
        let clock = ManualClock::new();
        let mut store = Store::new(clock.clone());
        store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        let shared = SharedStore::new(store);
        shared.set("k", b"new".to_vec());
        clock.advance_millis(1_000);
        assert_eq!(shared.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn counts_hits_and_misses() {
        let (shared, _) = new_shared();
        assert_eq!((shared.hits(), shared.misses()), (0, 0));

        shared.set("k", b"v".to_vec());
        shared.get("k");
        shared.get("k");
        shared.get("missing");
        assert_eq!((shared.hits(), shared.misses()), (2, 1));

        let mut batch = Batch::new();
        batch.remove("k");
        shared.apply(batch).unwrap();
        shared.get("k");
        assert_eq!((shared.hits(), shared.misses()), (2, 2));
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
    fn only_get_affects_counters() {
        let (shared, _) = new_shared();
        shared.set("k", b"v".to_vec());
        let mut batch = Batch::new();
        batch.remove("missing");
        assert!(shared.apply(batch).is_err());
        assert_eq!((shared.hits(), shared.misses()), (0, 0));
    }

    #[test]
    fn apply_succeeds_and_failures_change_nothing() {
        let (shared, _) = new_shared();
        shared.set("a", b"1".to_vec());

        let mut good = Batch::new();
        good.put("b", b"2".to_vec());
        good.remove("a");
        assert_eq!(shared.apply(good), Ok(()));

        let mut bad = Batch::new();
        bad.put("c", b"3".to_vec());
        bad.remove("a");
        assert_eq!(
            shared.apply(bad),
            Err(ApplyError::MissingKey {
                key: "a".to_owned(),
                index: 1
            })
        );

        assert_eq!(shared.get("a"), None);
        assert_eq!(shared.get("b"), Some(b"2".to_vec()));
        assert_eq!(shared.get("c"), None);
    }

    #[test]
    fn concurrent_writers_and_readers() {
        const THREADS: usize = 8;
        const KEYS_PER_THREAD: usize = 200;

        let (shared, _) = new_shared();
        let shared = Arc::new(shared);
        let barrier = Arc::new(Barrier::new(THREADS * 2));
        let mut handles = Vec::new();
        for thread_index in 0..THREADS {
            let writer_store = Arc::clone(&shared);
            let writer_barrier = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                writer_barrier.wait();
                for i in 0..KEYS_PER_THREAD {
                    writer_store.set(format!("{thread_index}:{i}"), i.to_le_bytes().to_vec());
                }
            }));
            let reader_store = Arc::clone(&shared);
            let reader_barrier = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                reader_barrier.wait();
                for i in 0..KEYS_PER_THREAD {
                    // Each value is either not yet written or fully written.
                    if let Some(value) = reader_store.get(&format!("{thread_index}:{i}")) {
                        assert_eq!(value, i.to_le_bytes());
                    }
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }

        let total_gets = (THREADS * KEYS_PER_THREAD) as u64;
        assert_eq!(shared.hits() + shared.misses(), total_gets);
        for thread_index in 0..THREADS {
            for i in 0..KEYS_PER_THREAD {
                assert_eq!(
                    shared.get(&format!("{thread_index}:{i}")),
                    Some(i.to_le_bytes().to_vec())
                );
            }
        }
    }

    #[test]
    fn concurrent_batches_are_never_seen_partly_applied() {
        const ROUNDS: u64 = 2_000;

        let (shared, _) = new_shared();
        shared.set("left", 0u64.to_le_bytes().to_vec());
        shared.set("right", 0u64.to_le_bytes().to_vec());
        let shared = Arc::new(shared);
        let done = Arc::new(AtomicBool::new(false));

        let writer_store = Arc::clone(&shared);
        let writer_done = Arc::clone(&done);
        let writer = thread::spawn(move || {
            for round in 1..=ROUNDS {
                let mut batch = Batch::new();
                batch.put("left", round.to_le_bytes().to_vec());
                batch.put("right", round.to_le_bytes().to_vec());
                writer_store.apply(batch).unwrap();
            }
            writer_done.store(true, Ordering::SeqCst);
        });

        let readers: Vec<_> = (0..4)
            .map(|_| {
                let reader_store = Arc::clone(&shared);
                let reader_done = Arc::clone(&done);
                thread::spawn(move || {
                    while !reader_done.load(Ordering::SeqCst) {
                        // Hold one read lock across both lookups to observe a
                        // single state of the store.
                        let store = reader_store.read();
                        assert_eq!(store.get("left"), store.get("right"));
                    }
                })
            })
            .collect();

        writer.join().unwrap();
        for reader in readers {
            reader.join().unwrap();
        }
        assert_eq!(shared.get("left"), Some(ROUNDS.to_le_bytes().to_vec()));
    }

    #[test]
    fn concurrent_hit_and_miss_counts_are_exact() {
        const THREADS: u64 = 8;
        const GETS_PER_THREAD: u64 = 1_000;

        let (shared, _) = new_shared();
        shared.set("present", b"v".to_vec());
        let shared = Arc::new(shared);
        let handles: Vec<_> = (0..THREADS)
            .map(|_| {
                let store = Arc::clone(&shared);
                thread::spawn(move || {
                    for _ in 0..GETS_PER_THREAD {
                        store.get("present");
                        store.get("absent");
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(shared.hits(), THREADS * GETS_PER_THREAD);
        assert_eq!(shared.misses(), THREADS * GETS_PER_THREAD);
    }

    /// A clock that panics while `panicking` is set.
    #[derive(Debug, Clone, Default)]
    struct FlakyClock {
        inner: ManualClock,
        panicking: Arc<AtomicBool>,
    }

    impl Clock for FlakyClock {
        fn now_millis(&self) -> u64 {
            assert!(!self.panicking.load(Ordering::SeqCst), "clock failure");
            self.inner.now_millis()
        }
    }

    #[test]
    fn store_stays_usable_after_panic_in_another_thread() {
        let clock = FlakyClock::default();
        let shared = Arc::new(SharedStore::new(Store::new(clock.clone())));
        shared.set("k", b"v".to_vec());

        clock.panicking.store(true, Ordering::SeqCst);
        let panicking_store = Arc::clone(&shared);
        let result = thread::spawn(move || {
            let mut batch = Batch::new();
            batch.put("k", b"changed".to_vec());
            batch.remove("k");
            panicking_store.apply(batch)
        })
        .join();
        assert!(result.is_err(), "the clock should have panicked");
        assert!(shared.store.is_poisoned());
        clock.panicking.store(false, Ordering::SeqCst);

        assert_eq!(shared.get("k"), Some(b"v".to_vec()));
        shared.set("k", b"new".to_vec());
        assert_eq!(shared.get("k"), Some(b"new".to_vec()));
    }
}
