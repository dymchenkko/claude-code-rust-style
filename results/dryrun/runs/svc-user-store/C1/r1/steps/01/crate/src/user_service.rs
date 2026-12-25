//! A thread-safe, caching front end for user lookups.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use crate::db::{ConnectionPool, UserRecord};

/// Cache slot for one user id.
///
/// A slot is created by the first thread that looks up an id. That thread runs the
/// query inside [`OnceLock::get_or_init`], and any thread that asks for the same id
/// while the query is in flight blocks on the same cell instead of issuing its own
/// query.
type Slot = Arc<OnceLock<Option<UserRecord>>>;

/// Looks up users, caching the ones it has already fetched.
///
/// `UserService` is `Send + Sync`; share one instance between request handlers
/// (for example behind an `Arc`). Concurrent lookups of the same id result in a
/// single database query.
///
/// Only users that exist are cached. Lookups of a missing id always query the
/// database, so a user created later is found without an explicit invalidation.
/// The cache is unbounded; call [`UserService::invalidate`] when a user changes.
#[derive(Debug)]
pub struct UserService {
    pool: ConnectionPool,
    cache: Mutex<HashMap<u64, Slot>>,
}

impl UserService {
    /// Creates a service that queries `pool` on cache misses.
    pub fn new(pool: ConnectionPool) -> Self {
        Self {
            pool,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// Returns the user with the given `id`, or `None` if there is no such user.
    ///
    /// Served from the cache when possible; otherwise queries the database and
    /// caches the result.
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        // Hold the map lock only long enough to find or create the slot, so a slow
        // query for one id never blocks lookups of other ids.
        let slot = Arc::clone(self.lock_cache().entry(id).or_default());

        // If the query panics, the cell stays empty and the next caller retries.
        let user = slot.get_or_init(|| self.pool.get().fetch_user(id)).clone();

        if user.is_none() {
            // Don't cache misses. Only remove our own slot: if the id was
            // invalidated and refetched meanwhile, the map holds a newer slot.
            let mut cache = self.lock_cache();
            if cache
                .get(&id)
                .is_some_and(|current| Arc::ptr_eq(current, &slot))
            {
                cache.remove(&id);
            }
        }
        user
    }

    /// Drops the user with the given `id` from the cache, so the next lookup
    /// queries the database again.
    ///
    /// A query that is already in flight when this is called does not repopulate
    /// the cache: its result goes only to the callers that were waiting for it.
    pub fn invalidate(&self, id: u64) {
        self.lock_cache().remove(&id);
    }

    fn lock_cache(&self) -> MutexGuard<'_, HashMap<u64, Slot>> {
        // The critical sections only touch the map and cannot leave it in an
        // inconsistent state, so a poisoned lock is safe to keep using.
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;
    use std::thread;

    use super::*;
    use crate::db::PoolStats;

    fn service_with_users() -> (UserService, PoolStats) {
        let (pool, stats) =
            ConnectionPool::open([(1, "alice".to_string()), (2, "bob".to_string())]);
        (UserService::new(pool), stats)
    }

    fn user(id: u64, name: &str) -> UserRecord {
        UserRecord {
            id,
            name: name.to_string(),
        }
    }

    #[test]
    fn is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<UserService>();
    }

    #[test]
    fn find_user_returns_existing_user() {
        let (service, _) = service_with_users();

        assert_eq!(service.find_user(1), Some(user(1, "alice")));
        assert_eq!(service.find_user(2), Some(user(2, "bob")));
    }

    #[test]
    fn find_user_returns_none_for_missing_user() {
        let (service, _) = service_with_users();

        assert_eq!(service.find_user(99), None);
    }

    #[test]
    fn repeated_lookups_are_served_from_cache() {
        let (service, stats) = service_with_users();

        for _ in 0..5 {
            assert_eq!(service.find_user(1), Some(user(1, "alice")));
        }

        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn missing_users_are_not_cached() {
        let (service, stats) = service_with_users();

        assert_eq!(service.find_user(99), None);
        assert_eq!(service.find_user(99), None);

        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_forces_requery() {
        let (service, stats) = service_with_users();
        service.find_user(1);

        service.invalidate(1);

        assert_eq!(service.find_user(1), Some(user(1, "alice")));
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_leaves_other_users_cached() {
        let (service, stats) = service_with_users();
        service.find_user(1);
        service.find_user(2);

        service.invalidate(1);
        service.find_user(2);

        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_of_uncached_user_is_noop() {
        let (service, stats) = service_with_users();

        service.invalidate(42);

        assert_eq!(service.find_user(1), Some(user(1, "alice")));
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_lookups_of_same_user_query_once() {
        const THREADS: usize = 16;
        let (service, stats) = service_with_users();
        let barrier = Barrier::new(THREADS);

        thread::scope(|s| {
            for _ in 0..THREADS {
                s.spawn(|| {
                    barrier.wait();
                    assert_eq!(service.find_user(1), Some(user(1, "alice")));
                });
            }
        });

        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_lookups_of_different_users_query_each_once() {
        const THREADS: usize = 16;
        let (service, stats) = service_with_users();
        let barrier = Barrier::new(THREADS);

        thread::scope(|s| {
            for i in 0..THREADS {
                let (service, barrier) = (&service, &barrier);
                s.spawn(move || {
                    barrier.wait();
                    let id = if i % 2 == 0 { 1 } else { 2 };
                    assert!(service.find_user(id).is_some());
                });
            }
        });

        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn concurrent_lookups_and_invalidations_stay_correct() {
        const THREADS: usize = 8;
        const ITERATIONS: usize = 50;
        let (service, _) = service_with_users();

        thread::scope(|s| {
            for i in 0..THREADS {
                let service = &service;
                s.spawn(move || {
                    for _ in 0..ITERATIONS {
                        if i % 4 == 0 {
                            service.invalidate(1);
                        } else {
                            assert_eq!(service.find_user(1), Some(user(1, "alice")));
                            assert_eq!(service.find_user(99), None);
                        }
                    }
                });
            }
        });

        // Once the dust settles, the cache works normally again.
        service.find_user(1);
        assert_eq!(service.find_user(1), Some(user(1, "alice")));
    }
}
