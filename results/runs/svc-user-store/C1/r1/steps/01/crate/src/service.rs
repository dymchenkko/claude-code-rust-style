//! A caching, thread-safe front end to the user database.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use crate::db::{ConnectionPool, UserRecord};

/// The cached result of looking up one user id.
///
/// The slot is created empty and filled by the first thread that looks the id up; any
/// other thread asking for the same id while that query is running waits for it instead
/// of issuing its own.
type Slot = Arc<OnceLock<Option<UserRecord>>>;

/// Looks up users, caching every user it has fetched.
///
/// `UserService` is `Send + Sync`: share one instance between request handlers (for
/// example behind an `Arc`). Concurrent lookups of the same uncached id run a single
/// query; lookups of different ids query in parallel.
///
/// Only users that exist are cached. Looking up a missing id queries the database each
/// time, so a user created later becomes visible without an explicit invalidation.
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
    /// Served from the cache when possible; otherwise queries the database and caches
    /// the user if found.
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        // Hold the map lock only long enough to find or create the slot, never across
        // a query, so lookups of other ids are not blocked.
        let slot = Arc::clone(self.lock_cache().entry(id).or_default());

        // Blocks while another thread is filling this slot. If that thread panics, the
        // slot stays empty and the next caller runs the query instead.
        let user = slot.get_or_init(|| self.pool.get().fetch_user(id)).clone();

        if user.is_none() {
            // Don't cache misses. Only remove the slot if it is still the one we used;
            // it may already have been invalidated and replaced by a newer one.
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

    /// Drops the user with the given `id` from the cache, so the next lookup queries
    /// the database again.
    ///
    /// A query for `id` that is already in flight still answers the callers waiting on
    /// it, but its result is not cached.
    pub fn invalidate(&self, id: u64) {
        self.lock_cache().remove(&id);
    }

    /// Locks the cache map.
    ///
    /// The map is never left half-updated (every critical section is a single map
    /// operation), so a lock poisoned by a panicking thread is still safe to use.
    fn lock_cache(&self) -> MutexGuard<'_, HashMap<u64, Slot>> {
        self.cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;
    use std::thread;

    use super::*;
    use crate::db::PoolStats;

    fn service() -> (UserService, PoolStats) {
        let (pool, stats) = ConnectionPool::open([(1, "alice".to_owned()), (2, "bob".to_owned())]);
        (UserService::new(pool), stats)
    }

    fn user(id: u64, name: &str) -> UserRecord {
        UserRecord {
            id,
            name: name.to_owned(),
        }
    }

    #[test]
    fn user_service_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<UserService>();
    }

    #[test]
    fn find_user_returns_existing_user() {
        let (service, _) = service();
        assert_eq!(service.find_user(1), Some(user(1, "alice")));
        assert_eq!(service.find_user(2), Some(user(2, "bob")));
    }

    #[test]
    fn find_user_returns_none_for_missing_user() {
        let (service, _) = service();
        assert_eq!(service.find_user(99), None);
    }

    #[test]
    fn repeated_lookups_are_served_from_cache() {
        let (service, stats) = service();
        for _ in 0..5 {
            assert_eq!(service.find_user(1), Some(user(1, "alice")));
        }
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn missing_users_are_not_cached() {
        let (service, stats) = service();
        assert_eq!(service.find_user(99), None);
        assert_eq!(service.find_user(99), None);
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_forces_a_new_query() {
        let (service, stats) = service();
        service.find_user(1);
        service.invalidate(1);
        assert_eq!(service.find_user(1), Some(user(1, "alice")));
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_only_affects_the_given_user() {
        let (service, stats) = service();
        service.find_user(1);
        service.find_user(2);
        service.invalidate(1);
        service.find_user(2);
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_of_uncached_user_is_a_no_op() {
        let (service, stats) = service();
        service.invalidate(1);
        assert_eq!(service.find_user(1), Some(user(1, "alice")));
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_lookups_of_same_user_query_once() {
        const THREADS: usize = 16;
        let (service, stats) = service();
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
    fn concurrent_lookups_of_different_users_each_query_once() {
        const THREADS_PER_USER: usize = 8;
        let (service, stats) = service();
        let barrier = Barrier::new(2 * THREADS_PER_USER);
        thread::scope(|s| {
            for i in 0..2 * THREADS_PER_USER {
                let (service, barrier) = (&service, &barrier);
                s.spawn(move || {
                    let (id, name) = if i % 2 == 0 { (1, "alice") } else { (2, "bob") };
                    barrier.wait();
                    assert_eq!(service.find_user(id), Some(user(id, name)));
                });
            }
        });
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn concurrent_lookups_and_invalidations_stay_correct() {
        const THREADS: usize = 8;
        let (service, _) = service();
        thread::scope(|s| {
            for i in 0..THREADS {
                let service = &service;
                s.spawn(move || {
                    for _ in 0..50 {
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
        // After the dust settles the cache still works normally.
        assert_eq!(service.find_user(1), Some(user(1, "alice")));
    }
}
