//! A caching, thread-safe front end to the user database.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use crate::db::{ConnectionPool, UserRecord};

/// A cache slot for one user ID.
///
/// The slot is filled at most once. Threads that look up the same uncached ID at the
/// same time share one slot, so only one of them queries the database while the others
/// wait for its result.
type Slot = Arc<OnceLock<Option<UserRecord>>>;

/// Looks up users, caching the ones it has already fetched.
///
/// `UserService` is `Send + Sync`; share one instance between threads (for example via
/// `Arc<UserService>`). Database queries run without holding the cache lock, so a slow
/// query for one user never blocks lookups of other users.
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
    /// Users that were found are cached, and later lookups are served from the cache
    /// until [`invalidate`](Self::invalidate) is called for them. Missing users are not
    /// cached, so a user created later is found by the next lookup.
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        let slot = Arc::clone(self.lock_cache().entry(id).or_default());
        // The cache lock is released here; only threads waiting on this one ID block.
        let user = slot.get_or_init(|| self.pool.get().fetch_user(id)).clone();
        if user.is_none() {
            self.remove_slot(id, &slot);
        }
        user
    }

    /// Drops the user with the given `id` from the cache, so the next lookup queries the
    /// database again.
    ///
    /// A query already in flight for `id` when this is called does not repopulate the
    /// cache, so its possibly stale result is never served to later lookups.
    pub fn invalidate(&self, id: u64) {
        self.lock_cache().remove(&id);
    }

    /// Removes `slot` from the cache if it is still the entry for `id`.
    fn remove_slot(&self, id: u64, slot: &Slot) {
        let mut cache = self.lock_cache();
        if cache
            .get(&id)
            .is_some_and(|current| Arc::ptr_eq(current, slot))
        {
            cache.remove(&id);
        }
    }

    fn lock_cache(&self) -> MutexGuard<'_, HashMap<u64, Slot>> {
        // The map is only touched by short operations that cannot leave it in an
        // inconsistent state, so a panic in another thread does not corrupt it.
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
            ConnectionPool::open([(1, "Ada".to_string()), (2, "Grace".to_string())]);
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

        assert_eq!(service.find_user(1), Some(user(1, "Ada")));
        assert_eq!(service.find_user(2), Some(user(2, "Grace")));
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
            assert_eq!(service.find_user(1), Some(user(1, "Ada")));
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
    fn invalidate_forces_next_lookup_to_query() {
        let (service, stats) = service_with_users();
        service.find_user(1);
        service.find_user(2);

        service.invalidate(1);

        assert_eq!(service.find_user(1), Some(user(1, "Ada")));
        assert_eq!(service.find_user(2), Some(user(2, "Grace")));
        assert_eq!(stats.queries(), 3);
    }

    #[test]
    fn invalidate_of_uncached_user_is_a_no_op() {
        let (service, stats) = service_with_users();

        service.invalidate(1);

        assert_eq!(service.find_user(1), Some(user(1, "Ada")));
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
                    assert_eq!(service.find_user(1), Some(user(1, "Ada")));
                });
            }
        });

        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_lookups_of_many_users_query_each_once() {
        const THREADS: usize = 8;
        const LOOKUPS_PER_THREAD: usize = 50;
        let (service, stats) = service_with_users();
        let barrier = Barrier::new(THREADS);

        thread::scope(|s| {
            for t in 0..THREADS {
                let (service, barrier) = (&service, &barrier);
                s.spawn(move || {
                    barrier.wait();
                    for i in 0..LOOKUPS_PER_THREAD {
                        let id = ((t + i) % 2 + 1) as u64;
                        assert_eq!(service.find_user(id).map(|u| u.id), Some(id));
                    }
                });
            }
        });

        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn concurrent_invalidation_keeps_results_correct() {
        const THREADS: usize = 8;
        let (service, _) = service_with_users();
        let barrier = Barrier::new(THREADS + 1);

        thread::scope(|s| {
            for _ in 0..THREADS {
                s.spawn(|| {
                    barrier.wait();
                    for _ in 0..50 {
                        assert_eq!(service.find_user(1), Some(user(1, "Ada")));
                        assert_eq!(service.find_user(99), None);
                    }
                });
            }
            s.spawn(|| {
                barrier.wait();
                for _ in 0..50 {
                    service.invalidate(1);
                    thread::yield_now();
                }
            });
        });

        // After the churn, the cache still works normally.
        service.invalidate(1);
        assert_eq!(service.find_user(1), Some(user(1, "Ada")));
    }
}
