//! The caching [`UserService`].

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use crate::db::{ConnectionPool, UserRecord};

/// One cache entry. The `OnceLock` is filled by exactly one thread; other threads that look up
/// the same id while the query is running block on it instead of issuing their own query.
type Slot = OnceLock<Option<UserRecord>>;

/// Looks up users, caching every user it has fetched.
///
/// `UserService` is a handle: cloning it is cheap and every clone shares the same pool and
/// cache, so one instance can be created at startup and handed to every request handler,
/// on any number of threads.
///
/// # Caching
///
/// - A user that was found is cached until [`invalidate`](Self::invalidate) is called for
///   its id. Entries are never evicted otherwise, so the cache grows with the number of
///   distinct users looked up.
/// - A lookup for an id with no user is *not* cached; asking again queries the database
///   again, so users created later are seen without needing an invalidation.
/// - Concurrent lookups of the same uncached id run a single query; the other callers wait
///   for its result.
///
/// # Examples
///
/// ```
/// use std::thread;
/// use userstore::UserService;
/// use userstore::db::ConnectionPool;
///
/// let (pool, stats) = ConnectionPool::open([(7, "Grace".to_string())]);
/// let users = UserService::new(pool);
///
/// thread::scope(|s| {
///     for _ in 0..4 {
///         let users = users.clone();
///         s.spawn(move || assert!(users.find_user(7).is_some()));
///     }
/// });
/// assert_eq!(stats.queries(), 1);
/// ```
#[derive(Clone)]
pub struct UserService {
    inner: Arc<Inner>,
}

struct Inner {
    pool: ConnectionPool,
    cache: Mutex<HashMap<u64, Arc<Slot>>>,
}

impl UserService {
    /// Creates a service that queries `pool` and starts with an empty cache.
    #[must_use]
    pub fn new(pool: ConnectionPool) -> Self {
        Self {
            inner: Arc::new(Inner { pool, cache: Mutex::new(HashMap::new()) }),
        }
    }

    /// Returns the user with the given `id`, or `None` if there is no such user.
    ///
    /// Served from the cache when possible; otherwise runs one query and caches the result
    /// if a user was found. The cache lock is never held while a query runs, so slow
    /// lookups of one id do not block lookups of other ids.
    #[must_use]
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        let slot = Arc::clone(self.inner.lock_cache().entry(id).or_default());

        // If the query panics, the slot stays empty and the next caller retries.
        let user = slot.get_or_init(|| self.inner.pool.get().fetch_user(id)).clone();

        if user.is_none() {
            // Don't cache misses. Only remove our own slot: it may already have been
            // invalidated and replaced by a newer one.
            let mut cache = self.inner.lock_cache();
            if cache.get(&id).is_some_and(|current| Arc::ptr_eq(current, &slot)) {
                cache.remove(&id);
            }
        }
        user
    }

    /// Drops the user with the given `id` from the cache, so the next lookup queries the
    /// database again.
    ///
    /// Lookups that start after this call returns never see a value fetched before it.
    /// Does nothing if `id` is not cached.
    pub fn invalidate(&self, id: u64) {
        self.inner.lock_cache().remove(&id);
    }
}

impl Inner {
    fn lock_cache(&self) -> MutexGuard<'_, HashMap<u64, Arc<Slot>>> {
        // The map is never left half-updated: no code that holds the lock can panic midway
        // through a mutation, so a poisoned lock still guards a consistent map.
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl fmt::Debug for UserService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cached = self.inner.lock_cache().values().filter(|slot| slot.get().is_some()).count();
        f.debug_struct("UserService").field("cached_users", &cached).finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;
    use std::thread;

    use super::*;
    use crate::db::PoolStats;

    fn service() -> (UserService, PoolStats) {
        let (pool, stats) =
            ConnectionPool::open([(1, "Ada".to_string()), (2, "Grace".to_string())]);
        (UserService::new(pool), stats)
    }

    fn user(id: u64, name: &str) -> UserRecord {
        UserRecord { id, name: name.to_string() }
    }

    #[test]
    fn is_send_sync_and_static() {
        fn assert_traits<T: Send + Sync + 'static>() {}
        assert_traits::<UserService>();
    }

    #[test]
    fn finds_existing_user() {
        let (users, _) = service();
        assert_eq!(users.find_user(1), Some(user(1, "Ada")));
        assert_eq!(users.find_user(2), Some(user(2, "Grace")));
    }

    #[test]
    fn missing_user_is_none_and_not_cached() {
        let (users, stats) = service();
        assert_eq!(users.find_user(99), None);
        assert_eq!(users.find_user(99), None);
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn repeated_lookups_are_served_from_cache() {
        let (users, stats) = service();
        for _ in 0..5 {
            assert_eq!(users.find_user(1), Some(user(1, "Ada")));
        }
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn clones_share_the_cache() {
        let (users, stats) = service();
        let other = users.clone();
        assert!(users.find_user(1).is_some());
        assert!(other.find_user(1).is_some());
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn invalidate_forces_a_new_query() {
        let (users, stats) = service();
        assert!(users.find_user(1).is_some());
        users.invalidate(1);
        assert_eq!(users.find_user(1), Some(user(1, "Ada")));
        assert_eq!(stats.queries(), 2);
        assert!(users.find_user(1).is_some());
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_only_affects_that_user() {
        let (users, stats) = service();
        assert!(users.find_user(1).is_some());
        assert!(users.find_user(2).is_some());
        users.invalidate(1);
        assert!(users.find_user(2).is_some());
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_uncached_id_is_a_no_op() {
        let (users, stats) = service();
        users.invalidate(1);
        users.invalidate(99);
        assert!(users.find_user(1).is_some());
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_lookups_of_one_user_query_once() {
        const THREADS: usize = 16;
        let (users, stats) = service();
        let barrier = Barrier::new(THREADS);
        thread::scope(|s| {
            for _ in 0..THREADS {
                s.spawn(|| {
                    barrier.wait();
                    assert_eq!(users.find_user(1), Some(user(1, "Ada")));
                });
            }
        });
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_mixed_lookups_and_invalidations() {
        const THREADS: u64 = 8;
        let (users, _) = service();
        thread::scope(|s| {
            for t in 0..THREADS {
                let users = users.clone();
                s.spawn(move || {
                    for i in 0..200 {
                        let id = (t + i) % 4; // ids 1 and 2 exist; 0 and 3 don't.
                        if i % 7 == 0 {
                            users.invalidate(id);
                        }
                        let found = users.find_user(id);
                        match id {
                            1 => assert_eq!(found, Some(user(1, "Ada"))),
                            2 => assert_eq!(found, Some(user(2, "Grace"))),
                            _ => assert_eq!(found, None),
                        }
                    }
                });
            }
        });
    }

    #[test]
    fn debug_reports_cached_users() {
        let (users, _) = service();
        let _ = users.find_user(1);
        let _ = users.find_user(99);
        assert_eq!(format!("{users:?}"), "UserService { cached_users: 1, .. }");
    }
}
