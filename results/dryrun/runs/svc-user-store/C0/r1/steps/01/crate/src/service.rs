//! A caching, thread-safe user lookup service.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use crate::db::{ConnectionPool, UserRecord};

/// One cache slot. The first thread to reach it runs the query; any other thread looking up
/// the same id at the same time blocks on the `OnceLock` and reuses that result instead of
/// issuing a duplicate query.
type Slot = Arc<OnceLock<Option<UserRecord>>>;

/// Looks up users, caching the ones it has fetched.
///
/// `UserService` is `Send + Sync`; share one instance between threads (e.g. behind an `Arc`).
///
/// * The cache-wide lock is only held for short map operations, never while a query runs, so
///   lookups for different ids proceed in parallel.
/// * Concurrent lookups for the same uncached id are coalesced into a single query.
/// * Only users that exist are cached. A lookup that finds no user is not remembered, so a
///   user created later is found on the next lookup.
/// * [`invalidate`](Self::invalidate) detaches the slot from the cache, so a query that was
///   already in flight can never write its (possibly stale) result back into the cache.
#[derive(Debug)]
pub struct UserService {
    pool: ConnectionPool,
    cache: Mutex<HashMap<u64, Slot>>,
}

impl UserService {
    /// Creates a service that queries through `pool`.
    pub fn new(pool: ConnectionPool) -> Self {
        Self { pool, cache: Mutex::new(HashMap::new()) }
    }

    /// Returns the user with the given id, or `None` if there is no such user.
    ///
    /// Served from the cache when possible; otherwise queries the database.
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        let slot = Arc::clone(self.cache().entry(id).or_default());

        let result = slot.get_or_init(|| self.pool.get().fetch_user(id)).clone();

        if result.is_none() {
            // Don't cache misses. Only remove the slot we used: if it was invalidated and a
            // newer slot has been inserted meanwhile, leave that one alone.
            let mut cache = self.cache();
            if cache.get(&id).is_some_and(|current| Arc::ptr_eq(current, &slot)) {
                cache.remove(&id);
            }
        }
        result
    }

    /// Drops the user with the given id from the cache, so the next lookup queries again.
    pub fn invalidate(&self, id: u64) {
        self.cache().remove(&id);
    }

    fn cache(&self) -> MutexGuard<'_, HashMap<u64, Slot>> {
        // The map is never left half-updated by a panic (no user code runs under the lock),
        // so recovering from poisoning is safe.
        self.cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::PoolStats;
    use std::sync::Barrier;
    use std::thread;

    const _: () = {
        const fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<UserService>();
    };

    fn service(rows: &[(u64, &str)]) -> (UserService, PoolStats) {
        let (pool, stats) = ConnectionPool::open(rows.iter().map(|&(id, n)| (id, n.to_owned())));
        (UserService::new(pool), stats)
    }

    fn user(id: u64, name: &str) -> UserRecord {
        UserRecord { id, name: name.to_owned() }
    }

    #[test]
    fn finds_existing_user() {
        let (svc, _) = service(&[(1, "alice"), (2, "bob")]);
        assert_eq!(svc.find_user(1), Some(user(1, "alice")));
        assert_eq!(svc.find_user(2), Some(user(2, "bob")));
    }

    #[test]
    fn missing_user_is_none() {
        let (svc, _) = service(&[(1, "alice")]);
        assert_eq!(svc.find_user(42), None);
    }

    #[test]
    fn repeated_lookups_are_served_from_cache() {
        let (svc, stats) = service(&[(1, "alice")]);
        for _ in 0..5 {
            assert_eq!(svc.find_user(1), Some(user(1, "alice")));
        }
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn misses_are_not_cached() {
        let (svc, stats) = service(&[]);
        assert_eq!(svc.find_user(7), None);
        assert_eq!(svc.find_user(7), None);
        assert_eq!(stats.queries(), 2);
        assert!(svc.cache().is_empty());
    }

    #[test]
    fn invalidate_forces_requery() {
        let (svc, stats) = service(&[(1, "alice"), (2, "bob")]);
        svc.find_user(1);
        svc.find_user(2);
        svc.invalidate(1);
        assert_eq!(svc.find_user(1), Some(user(1, "alice")));
        assert_eq!(svc.find_user(2), Some(user(2, "bob")));
        assert_eq!(stats.queries(), 3, "only the invalidated user is re-queried");
    }

    #[test]
    fn invalidate_unknown_id_is_noop() {
        let (svc, stats) = service(&[(1, "alice")]);
        svc.invalidate(99);
        svc.find_user(1);
        svc.invalidate(99);
        svc.find_user(1);
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_lookups_of_same_user_query_once() {
        let (svc, stats) = service(&[(1, "alice")]);
        let threads = 16;
        let barrier = Barrier::new(threads);
        thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    barrier.wait();
                    assert_eq!(svc.find_user(1), Some(user(1, "alice")));
                });
            }
        });
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_lookups_of_different_users() {
        let rows: Vec<(u64, String)> = (0..50).map(|i| (i, format!("user{i}"))).collect();
        let (pool, stats) = ConnectionPool::open(rows);
        let svc = UserService::new(pool);
        let threads = 8;
        let barrier = Barrier::new(threads);
        thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    barrier.wait();
                    for id in 0..60 {
                        let expected = (id < 50).then(|| user(id, &format!("user{id}")));
                        assert_eq!(svc.find_user(id), expected);
                    }
                });
            }
        });
        // Each existing user is fetched exactly once; misses may be queried by every thread.
        let q = stats.queries();
        assert!((50 + 10..=50 + 10 * threads).contains(&q), "queries = {q}");
        assert_eq!(svc.cache().len(), 50);
    }

    #[test]
    fn concurrent_lookups_and_invalidations() {
        let (svc, stats) = service(&[(1, "alice"), (2, "bob")]);
        thread::scope(|s| {
            for t in 0..8 {
                let svc = &svc;
                s.spawn(move || {
                    for i in 0..200 {
                        if (i + t) % 10 == 0 {
                            svc.invalidate(1);
                        }
                        assert_eq!(svc.find_user(1), Some(user(1, "alice")));
                        assert_eq!(svc.find_user(2), Some(user(2, "bob")));
                        assert_eq!(svc.find_user(3), None);
                    }
                });
            }
        });
        // The cache still works normally afterwards.
        let before = stats.queries();
        svc.find_user(1);
        svc.find_user(2);
        assert_eq!(stats.queries(), before);
        svc.invalidate(1);
        svc.find_user(1);
        assert_eq!(stats.queries(), before + 1);
    }

    #[test]
    fn shareable_through_arc() {
        let (svc, stats) = service(&[(1, "alice")]);
        let svc = Arc::new(svc);
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let svc = Arc::clone(&svc);
                thread::spawn(move || svc.find_user(1))
            })
            .collect();
        for h in handles {
            assert_eq!(h.join().unwrap(), Some(user(1, "alice")));
        }
        assert_eq!(stats.queries(), 1);
    }
}
