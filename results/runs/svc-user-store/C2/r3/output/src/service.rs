//! A caching, thread-safe user lookup service.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use crate::db::{ConnectionPool, UserRecord};

/// The result of one database lookup, shared by every caller waiting on it.
///
/// The cell is empty while the query is in flight; `get_or_init` makes concurrent
/// callers for the same id wait for the first caller's query instead of issuing their own.
type Slot = Arc<OnceLock<Option<UserRecord>>>;

/// Looks up users, caching them in memory so repeated lookups skip the database.
///
/// `UserService` is cheap to clone; clones share the same pool and cache, so one
/// instance can be handed to every request handler thread.
///
/// # Caching behavior
///
/// - Found users are cached until [`invalidate`](Self::invalidate) is called for their id.
/// - Lookups for ids that don't exist are *not* cached, so a user created later is found
///   on the next lookup.
/// - Concurrent lookups of the same uncached id are coalesced into a single query.
/// - The cache is unbounded; it grows with the number of distinct users looked up.
///
/// # Examples
///
/// ```
/// use userstore::UserService;
/// use userstore::db::ConnectionPool;
///
/// let (pool, stats) = ConnectionPool::open([(1, "Ada".to_string())]);
/// let service = UserService::new(pool);
///
/// assert_eq!(service.find_user(1).map(|u| u.name), Some("Ada".to_string()));
/// assert_eq!(service.find_user(1).map(|u| u.name), Some("Ada".to_string()));
/// assert_eq!(stats.queries(), 1);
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
    /// Creates a service that runs its queries against `pool`.
    #[must_use]
    pub fn new(pool: ConnectionPool) -> Self {
        Self {
            inner: Arc::new(Inner { pool, cache: Mutex::new(HashMap::new()) }),
        }
    }

    /// Returns the user with the given `id`, or `None` if there is no such user.
    ///
    /// Served from the cache when possible; otherwise queries the database and caches
    /// the user. If another thread is already querying this `id`, waits for its result
    /// instead of running a second query.
    #[must_use]
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        // Hold the map lock only long enough to find or create the slot, never across a query.
        let slot = Arc::clone(self.inner.lock_cache().entry(id).or_default());

        let user = slot.get_or_init(|| self.inner.pool.get().fetch_user(id)).clone();

        if user.is_none() {
            // Don't cache misses. Only remove our own slot: it may already have been
            // invalidated and replaced by a newer lookup.
            let mut cache = self.inner.lock_cache();
            if cache.get(&id).is_some_and(|current| Arc::ptr_eq(current, &slot)) {
                cache.remove(&id);
            }
        }

        user
    }

    /// Drops the user with the given `id` from the cache, so the next lookup queries again.
    ///
    /// A query already in flight for `id` still delivers its result to the callers waiting
    /// on it, but that result is not cached; lookups that start after this call returns
    /// always run a fresh query.
    pub fn invalidate(&self, id: u64) {
        self.inner.lock_cache().remove(&id);
    }
}

impl Inner {
    fn lock_cache(&self) -> MutexGuard<'_, HashMap<u64, Slot>> {
        // Every critical section leaves the map consistent, so a panic elsewhere while
        // holding the lock cannot corrupt it; recovering from poisoning is safe.
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl fmt::Debug for UserService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cached = self.inner.lock_cache().values().filter(|slot| slot.get().is_some()).count();
        f.debug_struct("UserService")
            .field("pool", &self.inner.pool)
            .field("cached_users", &cached)
            .finish_non_exhaustive()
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

    #[expect(clippy::unnecessary_wraps, reason = "compared against `find_user` results")]
    fn user(id: u64, name: &str) -> Option<UserRecord> {
        Some(UserRecord { id, name: name.to_string() })
    }

    #[test]
    fn is_send_sync_and_static() {
        fn assert_bounds<T: Send + Sync + 'static>() {}
        assert_bounds::<UserService>();
    }

    #[test]
    fn finds_existing_user() {
        let (service, _) = service();
        assert_eq!(service.find_user(1), user(1, "Ada"));
        assert_eq!(service.find_user(2), user(2, "Grace"));
    }

    #[test]
    fn missing_user_is_none() {
        let (service, _) = service();
        assert_eq!(service.find_user(99), None);
    }

    #[test]
    fn repeated_lookups_are_served_from_cache() {
        let (service, stats) = service();
        for _ in 0..5 {
            assert_eq!(service.find_user(1), user(1, "Ada"));
        }
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn misses_are_not_cached() {
        let (service, stats) = service();
        assert_eq!(service.find_user(99), None);
        assert_eq!(service.find_user(99), None);
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_forces_new_query() {
        let (service, stats) = service();
        assert_eq!(service.find_user(1), user(1, "Ada"));
        assert_eq!(service.find_user(2), user(2, "Grace"));
        service.invalidate(1);

        assert_eq!(service.find_user(1), user(1, "Ada"));
        assert_eq!(stats.queries(), 3);

        // Other entries are untouched.
        assert_eq!(service.find_user(2), user(2, "Grace"));
        assert_eq!(stats.queries(), 3);
    }

    #[test]
    fn invalidate_uncached_id_is_noop() {
        let (service, stats) = service();
        service.invalidate(42);
        assert_eq!(service.find_user(1), user(1, "Ada"));
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn clones_share_cache() {
        let (service, stats) = service();
        let clone = service.clone();
        assert_eq!(service.find_user(1), user(1, "Ada"));
        assert_eq!(clone.find_user(1), user(1, "Ada"));
        assert_eq!(stats.queries(), 1);

        clone.invalidate(1);
        assert_eq!(service.find_user(1), user(1, "Ada"));
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn concurrent_lookups_of_same_user_query_once() {
        const THREADS: usize = 32;
        let (service, stats) = service();
        let barrier = Barrier::new(THREADS);

        thread::scope(|s| {
            for _ in 0..THREADS {
                s.spawn(|| {
                    barrier.wait();
                    assert_eq!(service.find_user(1), user(1, "Ada"));
                });
            }
        });

        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_lookups_of_different_users() {
        const THREADS: usize = 16;
        let (service, stats) = service();
        let barrier = Barrier::new(THREADS);

        thread::scope(|s| {
            for i in 0..THREADS {
                let (service, barrier) = (&service, &barrier);
                s.spawn(move || {
                    barrier.wait();
                    let id = if i % 2 == 0 { 1 } else { 2 };
                    let expected = if id == 1 { user(1, "Ada") } else { user(2, "Grace") };
                    for _ in 0..10 {
                        assert_eq!(service.find_user(id), expected);
                    }
                });
            }
        });

        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn concurrent_lookups_and_invalidations() {
        const THREADS: usize = 8;
        let (service, stats) = service();
        let barrier = Barrier::new(THREADS + 1);

        thread::scope(|s| {
            for _ in 0..THREADS {
                s.spawn(|| {
                    barrier.wait();
                    for _ in 0..50 {
                        assert_eq!(service.find_user(1), user(1, "Ada"));
                    }
                });
            }
            s.spawn(|| {
                barrier.wait();
                for _ in 0..20 {
                    service.invalidate(1);
                    thread::yield_now();
                }
            });
        });

        // After the dust settles the cache works normally again.
        let before = stats.queries();
        service.invalidate(1);
        assert_eq!(service.find_user(1), user(1, "Ada"));
        assert_eq!(service.find_user(1), user(1, "Ada"));
        assert_eq!(stats.queries(), before + 1);
    }

    #[test]
    fn panic_in_another_thread_does_not_break_service() {
        let (service, _) = service();
        let result = thread::scope(|s| {
            s.spawn(|| {
                let _guard = service.inner.lock_cache();
                panic!("poison the cache lock");
            })
            .join()
        });
        assert!(result.is_err());
        assert_eq!(service.find_user(1), user(1, "Ada"));
    }

    #[test]
    fn debug_output() {
        let (service, _) = service();
        let _ = service.find_user(1);
        let debug = format!("{service:?}");
        assert!(debug.contains("UserService"));
        assert!(debug.contains("cached_users: 1"));
    }
}
