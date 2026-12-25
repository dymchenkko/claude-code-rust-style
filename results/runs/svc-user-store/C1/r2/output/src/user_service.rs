//! A caching, thread-safe front end for user lookups.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use crate::db::{ConnectionPool, UserRecord};

/// The cached result of one lookup. Threads asking for the same id while the
/// query is still running block on the cell and share its result instead of
/// issuing their own query.
type Slot = Arc<OnceLock<Option<UserRecord>>>;

/// Looks up users, caching found users in memory.
///
/// `UserService` is `Send + Sync`; share one instance between threads (for
/// example behind an [`Arc`]).
///
/// The cache lock is never held while a query runs, so lookups of different
/// ids proceed in parallel. Concurrent lookups of the same uncached id are
/// coalesced into a single query.
///
/// Only users that exist are cached. Lookups of a missing id always query the
/// database, so a user created later is found on the next lookup.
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

    /// Returns the user with the given `id`, or `None` if there is no such
    /// user.
    ///
    /// Served from the cache when possible; otherwise queries the database.
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        let slot = Arc::clone(self.lock_cache().entry(id).or_default());

        // The cache lock is released here, so the query below does not block
        // lookups of other ids.
        let user = slot.get_or_init(|| self.pool.get().fetch_user(id)).clone();

        if user.is_none() {
            // Don't cache misses. Remove only our own slot: if the entry was
            // invalidated and refilled meanwhile, the new slot belongs to
            // someone else.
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
    /// A query already in flight for `id` when this is called does not
    /// repopulate the cache: its result goes only to the lookups that were
    /// already waiting on it.
    pub fn invalidate(&self, id: u64) {
        self.lock_cache().remove(&id);
    }

    fn lock_cache(&self) -> MutexGuard<'_, HashMap<u64, Slot>> {
        // The map is never left in an inconsistent state while the lock is
        // held, so a panic in another thread is no reason to stop serving.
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
    fn service_is_send_and_sync() {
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
    fn repeated_lookup_is_served_from_cache() {
        let (service, stats) = service_with_users();

        service.find_user(1);
        let second = service.find_user(1);

        assert_eq!(second, Some(user(1, "alice")));
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn missing_user_is_not_cached() {
        let (service, stats) = service_with_users();

        service.find_user(99);
        service.find_user(99);

        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_forces_new_query() {
        let (service, stats) = service_with_users();
        service.find_user(1);

        service.invalidate(1);
        let after = service.find_user(1);

        assert_eq!(after, Some(user(1, "alice")));
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_affects_only_given_user() {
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

        service.invalidate(1);

        assert_eq!(service.find_user(1), Some(user(1, "alice")));
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_lookups_of_same_user_query_once() {
        const THREADS: usize = 16;
        let (service, stats) = service_with_users();
        let barrier = Barrier::new(THREADS);

        let results: Vec<_> = thread::scope(|s| {
            let handles: Vec<_> = (0..THREADS)
                .map(|_| {
                    s.spawn(|| {
                        barrier.wait();
                        service.find_user(1)
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });

        assert!(results.iter().all(|r| *r == Some(user(1, "alice"))));
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_mixed_lookups_return_correct_users() {
        const THREADS: usize = 8;
        const LOOKUPS_PER_THREAD: u64 = 50;
        let (service, _) = service_with_users();
        let barrier = Barrier::new(THREADS);

        thread::scope(|s| {
            for t in 0..THREADS as u64 {
                let service = &service;
                let barrier = &barrier;
                s.spawn(move || {
                    barrier.wait();
                    for i in 0..LOOKUPS_PER_THREAD {
                        let id = (t + i) % 3 + 1; // 1, 2, or 3 (missing).
                        if i % 7 == 0 {
                            service.invalidate(id);
                        }
                        let expected = match id {
                            1 => Some(user(1, "alice")),
                            2 => Some(user(2, "bob")),
                            _ => None,
                        };
                        assert_eq!(service.find_user(id), expected);
                    }
                });
            }
        });
    }
}
