//! Cached, thread-safe user lookups.
//!
//! [`UserService`] wraps a [`ConnectionPool`] and keeps users that were already fetched in
//! memory, so repeated lookups do not go back to the database.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use crate::db::{ConnectionPool, UserRecord};

/// One cache slot. It is filled by exactly one query, which concurrent lookups wait on.
type Slot = Arc<OnceLock<Option<UserRecord>>>;

/// Looks up users, caching every user that was found.
///
/// The service is cheap to [`Clone`]: clones share the same pool and the same cache, so a
/// single instance (or clones of it) can be handed to request handlers on many threads.
///
/// # Caching behavior
///
/// - A found user is cached until [`invalidate`](Self::invalidate) is called for its id.
/// - A missing user is *not* cached, so a user created later is seen on the next lookup.
/// - Concurrent lookups of the same uncached id run a single query; the other callers
///   wait for its result. Lookups of different ids never wait on each other's queries.
///
/// # Examples
///
/// ```
/// use userstore::UserService;
/// use userstore::db::ConnectionPool;
///
/// let (pool, stats) = ConnectionPool::open([(1, "Ada".to_owned())]);
/// let users = UserService::new(pool);
///
/// assert_eq!(users.find_user(1).map(|u| u.name), Some("Ada".to_owned()));
/// assert_eq!(users.find_user(1).map(|u| u.name), Some("Ada".to_owned()));
/// assert_eq!(stats.queries(), 1); // The second lookup was served from the cache.
///
/// users.invalidate(1);
/// let _ = users.find_user(1);
/// assert_eq!(stats.queries(), 2);
/// ```
#[derive(Clone)]
pub struct UserService {
    inner: Arc<Inner>,
}

struct Inner {
    pool: ConnectionPool,
    cache: Mutex<HashMap<u64, Slot>>,
}

impl UserService {
    /// Creates a service that queries `pool` and starts with an empty cache.
    #[must_use]
    pub fn new(pool: ConnectionPool) -> Self {
        Self { inner: Arc::new(Inner { pool, cache: Mutex::new(HashMap::new()) }) }
    }

    /// Returns the user with the given `id`, or `None` if there is no such user.
    ///
    /// Served from the cache when possible; otherwise runs one database query. The cache
    /// lock is never held while a query runs.
    #[must_use]
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        let slot = Arc::clone(self.inner.lock_cache().entry(id).or_default());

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

    /// Drops the user with the given `id` from the cache, so the next lookup queries again.
    ///
    /// A lookup that is already running when this is called may still return the old
    /// value, but its result is not cached: every lookup that starts after this call
    /// returns gets fresh data.
    pub fn invalidate(&self, id: u64) {
        self.inner.lock_cache().remove(&id);
    }
}

impl Inner {
    fn lock_cache(&self) -> MutexGuard<'_, HashMap<u64, Slot>> {
        // The map is only touched by single `insert`/`remove`/`entry` calls, which leave it
        // consistent even if a panic poisoned the lock, so recovering is sound.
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
        let (pool, stats) = ConnectionPool::open([(1, "Ada".to_owned()), (2, "Grace".to_owned())]);
        (UserService::new(pool), stats)
    }

    fn ada() -> UserRecord {
        UserRecord { id: 1, name: "Ada".to_owned() }
    }

    #[test]
    fn service_is_send_sync_and_static() {
        const fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<UserService>();
    }

    #[test]
    fn finds_existing_user() {
        let (users, _) = service();
        assert_eq!(users.find_user(1), Some(ada()));
    }

    #[test]
    fn missing_user_is_none() {
        let (users, _) = service();
        assert_eq!(users.find_user(99), None);
    }

    #[test]
    fn repeated_lookup_is_served_from_cache() {
        let (users, stats) = service();
        for _ in 0..5 {
            assert_eq!(users.find_user(1), Some(ada()));
        }
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn different_users_are_cached_separately() {
        let (users, stats) = service();
        assert_eq!(users.find_user(1), Some(ada()));
        assert_eq!(users.find_user(2).map(|u| u.name), Some("Grace".to_owned()));
        assert_eq!(users.find_user(1), Some(ada()));
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn misses_are_not_cached() {
        let (users, stats) = service();
        assert_eq!(users.find_user(99), None);
        assert_eq!(users.find_user(99), None);
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_forces_a_new_query() {
        let (users, stats) = service();
        let _ = users.find_user(1);
        users.invalidate(1);
        assert_eq!(users.find_user(1), Some(ada()));
        assert_eq!(stats.queries(), 2);
        assert_eq!(users.find_user(1), Some(ada()));
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_only_affects_given_user() {
        let (users, stats) = service();
        let _ = users.find_user(1);
        let _ = users.find_user(2);
        users.invalidate(2);
        let _ = users.find_user(1);
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_uncached_user_is_noop() {
        let (users, stats) = service();
        users.invalidate(1);
        assert_eq!(users.find_user(1), Some(ada()));
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn clones_share_the_cache() {
        let (users, stats) = service();
        let other = users.clone();
        let _ = users.find_user(1);
        assert_eq!(other.find_user(1), Some(ada()));
        assert_eq!(stats.queries(), 1);
        other.invalidate(1);
        let _ = users.find_user(1);
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn concurrent_lookups_of_same_user_query_once() {
        const THREADS: usize = 16;
        let (users, stats) = service();
        let barrier = Barrier::new(THREADS);

        thread::scope(|s| {
            for _ in 0..THREADS {
                s.spawn(|| {
                    barrier.wait();
                    assert_eq!(users.find_user(1), Some(ada()));
                });
            }
        });

        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_lookups_with_invalidation_stay_correct() {
        const THREADS: usize = 8;
        let (users, stats) = service();

        thread::scope(|s| {
            for t in 0..THREADS {
                let users = users.clone();
                s.spawn(move || {
                    for i in 0..50 {
                        if (t + i) % 7 == 0 {
                            users.invalidate(1);
                        }
                        assert_eq!(users.find_user(1), Some(ada()));
                        assert_eq!(users.find_user(99), None);
                    }
                });
            }
        });

        // After the dust settles, the user is cached again and no longer queried.
        let _ = users.find_user(1);
        let before = stats.queries();
        let _ = users.find_user(1);
        assert_eq!(stats.queries(), before);
    }

    #[test]
    fn debug_reports_cached_users() {
        let (users, _) = service();
        let _ = users.find_user(1);
        let _ = users.find_user(99);
        assert_eq!(format!("{users:?}"), "UserService { cached_users: 1, .. }");
    }
}
