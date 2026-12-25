//! A thread-safe handle to a [`Store`].

use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use super::persist::write_atomically;
use super::{Batch, BatchError, Store};
use crate::clock::Clock;

/// A [`Store`] that many threads can use at once.
///
/// `SharedStore` is a cheap handle: cloning it gives another handle to the
/// same store and the same hit/miss counters, so you can hand one clone to
/// each thread (or put a single one in an `Arc`; both work).
///
/// Reads (`get`, `len`, `save`) run concurrently with each other; writes
/// (`set`, `delete`, `apply`, ...) take exclusive access. Each call is atomic:
/// in particular, other threads see either none or all of a batch.
pub struct SharedStore<C: Clock> {
    inner: Arc<Inner<C>>,
}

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

impl<C: Clock> std::fmt::Debug for SharedStore<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedStore")
            .field("len", &self.len())
            .field("hits", &self.hits())
            .field("misses", &self.misses())
            .finish_non_exhaustive()
    }
}

impl<C: Clock> SharedStore<C> {
    /// Wraps `store` for shared use. Hit and miss counters start at zero.
    pub fn new(store: Store<C>) -> Self {
        Self {
            inner: Arc::new(Inner {
                store: RwLock::new(store),
                hits: AtomicU64::new(0),
                misses: AtomicU64::new(0),
            }),
        }
    }

    /// Like [`Store::get`]. Counts a hit if a value is returned and a miss otherwise.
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

    /// Like [`Store::set`].
    pub fn set(&self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        let (key, value) = (key.into(), value.into());
        self.write().set(key, value);
    }

    /// Like [`Store::set_with_ttl`].
    pub fn set_with_ttl(&self, key: impl Into<String>, value: impl Into<Vec<u8>>, ttl: Duration) {
        let (key, value) = (key.into(), value.into());
        self.write().set_with_ttl(key, value, ttl);
    }

    /// Like [`Store::delete`].
    pub fn delete(&self, key: &str) -> bool {
        self.write().delete(key)
    }

    /// Like [`Store::apply`]: all of the batch or none of it, and other
    /// threads never observe a partially applied batch.
    pub fn apply(&self, batch: Batch) -> Result<(), BatchError> {
        self.write().apply(batch)
    }

    /// Like [`Store::len`].
    pub fn len(&self) -> usize {
        self.read().len()
    }

    /// Like [`Store::is_empty`].
    pub fn is_empty(&self) -> bool {
        self.read().is_empty()
    }

    /// Like [`Store::save`]: writes a consistent snapshot of the store.
    ///
    /// The store is locked only while the snapshot is taken in memory, not
    /// while it is written to disk, so a slow disk doesn't block other threads.
    pub fn save(&self, path: impl AsRef<Path>) -> io::Result<()> {
        let bytes = self.read().encode();
        write_atomically(path.as_ref(), &bytes)
    }

    /// Number of [`get`](Self::get) calls that returned a value, across all handles.
    pub fn hits(&self) -> u64 {
        self.inner.hits.load(Ordering::Relaxed)
    }

    /// Number of [`get`](Self::get) calls that returned `None`, across all handles.
    pub fn misses(&self) -> u64 {
        self.inner.misses.load(Ordering::Relaxed)
    }

    // A panic while the lock is held (e.g. from a user-supplied `Clock`)
    // poisons it. Every `Store` operation leaves the store valid at any point
    // a panic could occur (`apply` validates before mutating), so we keep
    // serving rather than propagating the panic to every other thread.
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
    use super::*;
    use crate::clock::{ManualClock, SystemClock};
    use std::thread;

    fn shared() -> (SharedStore<ManualClock>, ManualClock) {
        let clock = ManualClock::new();
        (SharedStore::new(Store::new(clock.clone())), clock)
    }

    #[test]
    fn is_send_and_sync() {
        fn check<T: Send + Sync + 'static>() {}
        check::<SharedStore<SystemClock>>();
        check::<SharedStore<ManualClock>>();
    }

    #[test]
    fn wraps_existing_store_contents() {
        let mut s = Store::new(ManualClock::new());
        s.set("pre", b"existing".to_vec());
        let shared = SharedStore::new(s);
        assert_eq!(shared.get("pre"), Some(b"existing".to_vec()));
        assert_eq!(shared.len(), 1);
    }

    #[test]
    fn basic_operations_match_store() {
        let (s, clock) = shared();
        s.set("a", b"1".to_vec());
        s.set_with_ttl("t", b"2".to_vec(), Duration::from_millis(10));
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.len(), 2);
        clock.advance_millis(10);
        assert_eq!(s.get("t"), None);
        assert!(s.delete("a"));
        assert!(!s.delete("a"));
        assert!(s.is_empty());
    }

    #[test]
    fn hits_and_misses_are_counted() {
        let (s, clock) = shared();
        assert_eq!((s.hits(), s.misses()), (0, 0));
        s.set("a", b"1".to_vec());
        s.set_with_ttl("t", b"2".to_vec(), Duration::from_millis(5));
        s.get("a");
        s.get("a");
        s.get("t");
        s.get("missing");
        clock.advance_millis(5);
        s.get("t"); // expired: a miss
        assert_eq!((s.hits(), s.misses()), (3, 2));
    }

    #[test]
    fn only_get_affects_counters() {
        let (s, _) = shared();
        s.set("a", b"1".to_vec());
        s.delete("missing");
        s.len();
        let mut b = Batch::new();
        b.remove("missing");
        assert!(s.apply(b).is_err());
        assert_eq!((s.hits(), s.misses()), (0, 0));
    }

    #[test]
    fn clones_share_data_and_counters() {
        let (a, _) = shared();
        let b = a.clone();
        a.set("k", b"v".to_vec());
        assert_eq!(b.get("k"), Some(b"v".to_vec()));
        assert_eq!(a.get("nope"), None);
        assert_eq!((a.hits(), a.misses()), (1, 1));
        assert_eq!((b.hits(), b.misses()), (1, 1));
    }

    #[test]
    fn apply_success_and_failure() {
        let (s, _) = shared();
        s.set("a", b"1".to_vec());
        let mut ok = Batch::new();
        ok.remove("a").put("b", b"2".to_vec());
        s.apply(ok).unwrap();
        assert_eq!(s.get("a"), None);
        assert_eq!(s.get("b"), Some(b"2".to_vec()));

        let mut bad = Batch::new();
        bad.put("c", b"3".to_vec()).remove("a");
        let err = s.apply(bad).unwrap_err();
        assert_eq!(
            err,
            BatchError::KeyNotFound {
                key: "a".into(),
                index: 1
            }
        );
        assert_eq!(s.get("c"), None);
    }

    #[test]
    fn concurrent_writers_and_readers_count_exactly() {
        const THREADS: usize = 8;
        const OPS: usize = 2_000;
        let s = SharedStore::new(Store::new(SystemClock));
        thread::scope(|scope| {
            for t in 0..THREADS {
                let s = &s;
                scope.spawn(move || {
                    for i in 0..OPS {
                        let key = format!("t{t}-{i}");
                        assert_eq!(s.get(&key), None);
                        s.set(key.clone(), i.to_le_bytes().to_vec());
                        assert_eq!(s.get(&key), Some(i.to_le_bytes().to_vec()));
                    }
                });
            }
        });
        assert_eq!(s.len(), THREADS * OPS);
        assert_eq!(s.hits(), (THREADS * OPS) as u64);
        assert_eq!(s.misses(), (THREADS * OPS) as u64);
    }

    #[test]
    fn readers_never_see_a_partial_batch() {
        // Each batch swaps which of two key sets is present, keeping exactly
        // N keys live. A reader that saw half a batch would see a different count.
        const N: usize = 50;
        let s = SharedStore::new(Store::new(SystemClock));
        for i in 0..N {
            s.set(format!("even{i}"), b"x".to_vec());
        }
        let stop = std::sync::atomic::AtomicBool::new(false);
        thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    while !stop.load(Ordering::Relaxed) {
                        assert_eq!(s.len(), N);
                    }
                });
            }
            for round in 0..500 {
                let (from, to) = if round % 2 == 0 {
                    ("even", "odd")
                } else {
                    ("odd", "even")
                };
                let mut b = Batch::new();
                for i in 0..N {
                    b.remove(format!("{from}{i}"))
                        .put(format!("{to}{i}"), b"x".to_vec());
                }
                s.apply(b).unwrap();
            }
            stop.store(true, Ordering::Relaxed);
        });
        assert_eq!(s.len(), N);
    }

    #[test]
    fn concurrent_failing_batches_leave_store_unchanged() {
        let s = SharedStore::new(Store::new(SystemClock));
        s.set("base", b"b".to_vec());
        thread::scope(|scope| {
            for t in 0..4 {
                let s = &s;
                scope.spawn(move || {
                    for i in 0..500 {
                        let mut b = Batch::new();
                        b.put(format!("t{t}-{i}"), b"x".to_vec())
                            .remove("never-there");
                        assert!(s.apply(b).is_err());
                    }
                });
            }
        });
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn save_from_shared_store_round_trips() {
        let dir = std::env::temp_dir().join(format!("kvlite-shared-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("s.kv");
        let (s, _) = shared();
        s.set("k", b"v".to_vec());
        s.save(&path).unwrap();
        let loaded = Store::load(&path, ManualClock::new()).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(loaded.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn keeps_working_after_a_thread_panics_holding_the_lock() {
        // A clock that panics on demand, to poison the lock mid-operation.
        #[derive(Clone, Default)]
        struct FlakyClock(Arc<std::sync::atomic::AtomicBool>);
        impl Clock for FlakyClock {
            fn now_millis(&self) -> u64 {
                if self.0.load(Ordering::SeqCst) {
                    panic!("clock failure");
                }
                0
            }
        }

        let clock = FlakyClock::default();
        let s = SharedStore::new(Store::new(clock.clone()));
        s.set("a", b"1".to_vec());
        clock.0.store(true, Ordering::SeqCst);
        let result = thread::scope(|scope| {
            scope
                .spawn(|| {
                    let mut b = Batch::new();
                    b.put("b", b"2".to_vec());
                    s.apply(b)
                })
                .join()
        });
        assert!(result.is_err(), "apply should have panicked");
        clock.0.store(false, Ordering::SeqCst);

        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(
            s.get("b"),
            None,
            "panicked batch must not be partially applied"
        );
        s.set("c", b"3".to_vec());
        assert_eq!(s.len(), 2);
    }
}
