//! A caching, thread-safe front end for user lookups.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use crate::db::{ConnectionPool, UserRecord};

/// One cache entry. It is created empty when a lookup for its id starts and filled
/// exactly once by the database query; concurrent lookups of the same id wait on it
/// instead of issuing their own queries.
type Slot = Arc<OnceLock<Option<UserRecord>>>;

/// Looks users up in the database and caches the results in memory.
///
/// `UserService` is `Send + Sync`; share one instance between threads (e.g. in an
/// `Arc`). Concurrent lookups of the same uncached user are coalesced into a single
/// query. Lookups of different users never wait on each other's queries.
///
/// Only users that exist are cached: a lookup that finds no user is not remembered,
/// so a user created later is found by the next lookup.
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
    /// Served from the cache when possible; otherwise queries the database once and
    /// caches the result.
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        // Hold the map lock only long enough to find or create the slot, never
        // across a query.
        let slot = Arc::clone(self.lock_cache().entry(id).or_default());

        // Exactly one caller runs the query; others for the same id block here until
        // it finishes. If the query panics, the slot stays empty and a waiter retries.
        let user = slot.get_or_init(|| self.pool.get().fetch_user(id)).clone();

        if user.is_none() {
            // Don't cache misses. Remove the slot only if it is still ours: it may
            // already have been invalidated and replaced by a newer lookup.
            let mut cache = self.lock_cache();
            if cache.get(&id).is_some_and(|current| Arc::ptr_eq(current, &slot)) {
                cache.remove(&id);
            }
        }
        user
    }

    /// Drops the user from the cache so the next lookup queries the database again.
    ///
    /// If a query for this user is in flight, its result is not cached: lookups that
    /// start after `invalidate` returns always issue a fresh query.
    pub fn invalidate(&self, id: u64) {
        self.lock_cache().remove(&id);
    }

    fn lock_cache(&self) -> MutexGuard<'_, HashMap<u64, Slot>> {
        // The map is never left in an inconsistent state (no user code runs while the
        // lock is held), so a poisoned lock is safe to keep using.
        self.cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::PoolStats;
    use std::sync::Barrier;
    use std::thread;

    fn service() -> (UserService, PoolStats) {
        let (pool, stats) =
            ConnectionPool::open([(1, "alice".to_string()), (2, "bob".to_string())]);
        (UserService::new(pool), stats)
    }

    fn user(id: u64, name: &str) -> UserRecord {
        UserRecord { id, name: name.to_string() }
    }

    #[test]
    fn is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<UserService>();
    }

    #[test]
    fn finds_existing_user() {
        let (svc, _) = service();
        assert_eq!(svc.find_user(1), Some(user(1, "alice")));
        assert_eq!(svc.find_user(2), Some(user(2, "bob")));
    }

    #[test]
    fn missing_user_is_none() {
        let (svc, _) = service();
        assert_eq!(svc.find_user(99), None);
    }

    #[test]
    fn repeated_lookups_are_served_from_cache() {
        let (svc, stats) = service();
        for _ in 0..5 {
            assert_eq!(svc.find_user(1), Some(user(1, "alice")));
        }
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn users_are_cached_independently() {
        let (svc, stats) = service();
        svc.find_user(1);
        svc.find_user(2);
        svc.find_user(1);
        svc.find_user(2);
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn misses_are_not_cached() {
        let (svc, stats) = service();
        assert_eq!(svc.find_user(99), None);
        assert_eq!(svc.find_user(99), None);
        assert_eq!(stats.queries(), 2);
        assert!(svc.lock_cache().is_empty());
    }

    #[test]
    fn invalidate_forces_requery() {
        let (svc, stats) = service();
        svc.find_user(1);
        svc.invalidate(1);
        assert_eq!(svc.find_user(1), Some(user(1, "alice")));
        assert_eq!(stats.queries(), 2);
        svc.find_user(1);
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_only_affects_that_user() {
        let (svc, stats) = service();
        svc.find_user(1);
        svc.find_user(2);
        svc.invalidate(1);
        svc.find_user(2);
        assert_eq!(stats.queries(), 2);
        svc.find_user(1);
        assert_eq!(stats.queries(), 3);
    }

    #[test]
    fn invalidate_uncached_user_is_noop() {
        let (svc, stats) = service();
        svc.invalidate(1);
        svc.invalidate(99);
        assert_eq!(svc.find_user(1), Some(user(1, "alice")));
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_lookups_of_same_user_query_once() {
        let (svc, stats) = service();
        let threads = 32;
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
    fn concurrent_mixed_workload() {
        let (svc, stats) = service();
        let threads = 16;
        let barrier = Barrier::new(threads);
        thread::scope(|s| {
            for t in 0..threads {
                let (svc, barrier) = (&svc, &barrier);
                s.spawn(move || {
                    barrier.wait();
                    for i in 0..50u64 {
                        match (t as u64 + i) % 4 {
                            0 => assert_eq!(svc.find_user(1), Some(user(1, "alice"))),
                            1 => assert_eq!(svc.find_user(2), Some(user(2, "bob"))),
                            2 => assert_eq!(svc.find_user(99), None),
                            _ => svc.invalidate(1),
                        }
                    }
                });
            }
        });
        // After the dust settles the cache still works normally.
        let before = stats.queries();
        assert_eq!(svc.find_user(2), Some(user(2, "bob")));
        assert_eq!(svc.find_user(1), Some(user(1, "alice")));
        assert_eq!(svc.find_user(1), Some(user(1, "alice")));
        assert!(stats.queries() - before <= 1); // user 1 may have been invalidated last
    }

    #[test]
    fn works_when_shared_through_arc() {
        let (svc, stats) = service();
        let svc = Arc::new(svc);
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let svc = Arc::clone(&svc);
                thread::spawn(move || svc.find_user(2))
            })
            .collect();
        for h in handles {
            assert_eq!(h.join().unwrap(), Some(user(2, "bob")));
        }
        assert_eq!(stats.queries(), 1);
    }
}
