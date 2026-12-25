//! A thread-safe wrapper around [`Store`].

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::batch::{Batch, BatchError};
use crate::clock::Clock;
use crate::store::Store;

/// A [`Store`] that can be used from many threads at once.
///
/// `SharedStore` is `Send + Sync`; share it with `Arc<SharedStore<_>>`.
///
/// Internally it holds a read-write lock: any number of [`get`](Self::get)
/// calls run in parallel, while [`set`](Self::set) and
/// [`apply`](Self::apply) take exclusive access. A batch is therefore atomic
/// for other threads too: no reader ever sees part of one.
///
/// If a thread panics while holding the lock, the store stays usable: every
/// `Store` operation leaves it consistent at all times, so lock poisoning is
/// ignored rather than turned into a panic in every other thread.
#[derive(Debug)]
pub struct SharedStore<C: Clock> {
    store: RwLock<Store<C>>,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl<C: Clock> SharedStore<C> {
    /// Wraps `store` for shared use. Hit and miss counters start at zero.
    pub fn new(store: Store<C>) -> Self {
        Self { store: RwLock::new(store), hits: AtomicU64::new(0), misses: AtomicU64::new(0) }
    }

    /// Like [`Store::get`]. Counts a hit if a live value was found, a miss
    /// otherwise (missing or expired).
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let value = self.read().get(key);
        let counter = if value.is_some() { &self.hits } else { &self.misses };
        counter.fetch_add(1, Ordering::Relaxed);
        value
    }

    /// Like [`Store::set`].
    pub fn set(&self, key: impl Into<String>, value: Vec<u8>) {
        self.write().set(key, value);
    }

    /// Like [`Store::apply`]: all changes or none, and other threads never
    /// observe a partially applied batch.
    pub fn apply(&self, batch: Batch) -> Result<(), BatchError> {
        self.write().apply(batch)
    }

    /// Number of [`get`](Self::get) calls that returned a value.
    pub fn hits(&self) -> u64 {
        self.hits.load(Ordering::Relaxed)
    }

    /// Number of [`get`](Self::get) calls that returned `None`.
    ///
    /// `hits` and `misses` are separate counters; while other threads are
    /// calling `get`, two consecutive reads of them are not a single
    /// consistent snapshot.
    pub fn misses(&self) -> u64 {
        self.misses.load(Ordering::Relaxed)
    }

    /// Unwraps the inner store, e.g. once all other threads are done.
    pub fn into_inner(self) -> Store<C> {
        self.store.into_inner().unwrap_or_else(PoisonError::into_inner)
    }

    fn read(&self) -> RwLockReadGuard<'_, Store<C>> {
        self.store.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, Store<C>> {
        self.store.write().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{ManualClock, SystemClock};
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::thread;
    use std::time::Duration;

    fn shared() -> (SharedStore<ManualClock>, ManualClock) {
        let clock = ManualClock::new();
        (SharedStore::new(Store::new(clock.clone())), clock)
    }

    #[test]
    fn is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<SharedStore<SystemClock>>();
        assert_send_sync::<SharedStore<ManualClock>>();
    }

    #[test]
    fn get_set_apply_match_store() {
        let (s, _) = shared();
        s.set("a", b"1".to_vec());
        assert_eq!(s.get("a"), Some(b"1".to_vec()));

        let mut b = Batch::new();
        b.put("b", b"2".to_vec()).remove("a");
        s.apply(b).unwrap();
        assert_eq!(s.get("a"), None);
        assert_eq!(s.get("b"), Some(b"2".to_vec()));

        let mut bad = Batch::new();
        bad.put("c", b"3".to_vec()).remove("a");
        assert_eq!(s.apply(bad).unwrap_err(), BatchError::RemoveMissing { key: "a".into(), index: 1 });
        assert_eq!(s.get("c"), None);
    }

    #[test]
    fn existing_store_contents_and_ttls_are_kept() {
        let clock = ManualClock::new();
        let mut store = Store::new(clock.clone());
        store.set_with_ttl("t", b"x".to_vec(), Duration::from_millis(10));
        let s = SharedStore::new(store);
        assert_eq!(s.get("t"), Some(b"x".to_vec()));
        clock.advance_millis(10);
        assert_eq!(s.get("t"), None);
        assert_eq!((s.hits(), s.misses()), (1, 1));
    }

    #[test]
    fn hits_and_misses_count_gets_only() {
        let (s, c) = shared();
        assert_eq!((s.hits(), s.misses()), (0, 0));
        s.get("nope");
        s.set("a", b"1".to_vec());
        s.get("a");
        s.get("a");
        s.apply(Batch::new()).unwrap();
        assert_eq!((s.hits(), s.misses()), (2, 1));

        let mut b = Batch::new();
        b.remove("a");
        s.apply(b).unwrap();
        s.get("a");
        assert_eq!((s.hits(), s.misses()), (2, 2));
        c.advance_millis(1);
        assert_eq!((s.hits(), s.misses()), (2, 2));
    }

    #[test]
    fn concurrent_gets_and_sets_are_all_counted() {
        const THREADS: usize = 8;
        const OPS: usize = 2_000;
        let s = Arc::new(SharedStore::new(Store::new(SystemClock)));
        let handles: Vec<_> = (0..THREADS)
            .map(|t| {
                let s = Arc::clone(&s);
                thread::spawn(move || {
                    for i in 0..OPS {
                        let key = format!("{t}-{i}");
                        assert_eq!(s.get(&key), None); // miss
                        s.set(key.clone(), i.to_le_bytes().to_vec());
                        assert_eq!(s.get(&key), Some(i.to_le_bytes().to_vec())); // hit
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        let n = (THREADS * OPS) as u64;
        assert_eq!((s.hits(), s.misses()), (n, n));
        assert_eq!(Arc::into_inner(s).unwrap().into_inner().len(), THREADS * OPS);
    }

    #[test]
    fn readers_never_see_a_partial_batch() {
        // A writer repeatedly moves a token between "left" and "right" in one
        // batch (remove one, put the other). Readers check, under a single
        // read lock, that exactly one side holds it at every instant.
        let (s, _) = shared();
        s.set("left", b"token".to_vec());
        let s = Arc::new(s);
        let stop = Arc::new(AtomicBool::new(false));

        let readers: Vec<_> = (0..4)
            .map(|_| {
                let (s, stop) = (Arc::clone(&s), Arc::clone(&stop));
                thread::spawn(move || {
                    let mut checks = 0u64;
                    while !stop.load(Ordering::Relaxed) {
                        let st = s.read();
                        let (l, r) = (st.get("left").is_some(), st.get("right").is_some());
                        assert!(l ^ r, "partial batch observed: left={l} right={r}");
                        checks += 1;
                    }
                    checks
                })
            })
            .collect();

        for i in 0..5_000 {
            let (from, to) = if i % 2 == 0 { ("left", "right") } else { ("right", "left") };
            let mut b = Batch::new();
            b.remove(from).put(to, b"token".to_vec());
            s.apply(b).unwrap();
        }
        stop.store(true, Ordering::Relaxed);
        for r in readers {
            assert!(r.join().unwrap() > 0);
        }
    }

    #[test]
    fn concurrent_conflicting_batches_each_succeed_or_fail_whole() {
        // Many threads race to remove the same single key. Exactly one wins;
        // the losers fail without applying their puts.
        let (s, _) = shared();
        s.set("prize", b"x".to_vec());
        let s = Arc::new(s);
        let handles: Vec<_> = (0..16)
            .map(|t| {
                let s = Arc::clone(&s);
                thread::spawn(move || {
                    let mut b = Batch::new();
                    b.put(format!("winner-{t}"), vec![]).remove("prize");
                    s.apply(b).is_ok()
                })
            })
            .collect();
        let wins = handles.into_iter().map(|h| h.join().unwrap()).filter(|&w| w).count();
        assert_eq!(wins, 1);
        assert_eq!(s.read().len(), 1, "only the winner's put may exist");
    }

    #[test]
    fn survives_a_panic_while_lock_is_held() {
        let (s, _) = shared();
        s.set("a", b"1".to_vec());
        let s = Arc::new(s);
        let s2 = Arc::clone(&s);
        let result = thread::spawn(move || {
            let _guard = s2.write();
            panic!("handler crashed");
        })
        .join();
        assert!(result.is_err());
        assert!(s.store.is_poisoned());
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        s.set("b", b"2".to_vec());
        assert_eq!(s.get("b"), Some(b"2".to_vec()));
    }
}
