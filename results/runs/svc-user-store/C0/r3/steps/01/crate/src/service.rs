//! A caching, thread-safe front end to the user table.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use crate::db::{ConnectionPool, UserRecord};

/// One cache entry. It is filled exactly once, by whichever thread looks the user up
/// first; other threads asking for the same id at the same time wait for that result
/// instead of issuing their own query.
type Slot = Arc<OnceLock<Option<UserRecord>>>;

/// Looks up users, caching every user it has fetched.
///
/// `UserService` is `Send + Sync`: share one instance between request handlers (for
/// example behind an `Arc`). The cache lock is only held briefly to find or remove an
/// entry, never while a query runs, so slow queries for one user do not block lookups
/// of other users.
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
    /// Users that were found are cached, and later lookups are served from the cache
    /// until [`invalidate`](Self::invalidate) is called. "No such user" is not cached,
    /// so a user created later is found on the next lookup.
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        let slot = Arc::clone(self.lock().entry(id).or_default());

        // Runs the query at most once per slot; concurrent callers block here until it
        // is done. If the query panics, the slot stays empty and the next caller retries.
        let user = slot.get_or_init(|| self.pool.get().fetch_user(id)).clone();

        if user.is_none() {
            // Don't remember misses. Only remove the slot if it is still the one we used:
            // it may already have been invalidated and replaced by a newer lookup.
            let mut cache = self.lock();
            if cache.get(&id).is_some_and(|current| Arc::ptr_eq(current, &slot)) {
                cache.remove(&id);
            }
        }
        user
    }

    /// Drops the cached entry for `id`, so the next lookup queries the database again.
    ///
    /// A query already in flight when this is called still delivers its result to the
    /// callers waiting on it, but that result is not put back into the cache.
    pub fn invalidate(&self, id: u64) {
        self.lock().remove(&id);
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<u64, Slot>> {
        // Nothing panics while the lock is held, but don't let a poisoned lock take the
        // whole service down if that ever changes: the map is always consistent.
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

    fn user(id: u64, name: &str) -> Option<UserRecord> {
        Some(UserRecord { id, name: name.to_string() })
    }

    #[test]
    fn is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<UserService>();
    }

    #[test]
    fn finds_existing_user() {
        let (svc, _) = service();
        assert_eq!(svc.find_user(1), user(1, "alice"));
        assert_eq!(svc.find_user(2), user(2, "bob"));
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
            assert_eq!(svc.find_user(1), user(1, "alice"));
        }
        assert_eq!(stats.queries(), 1);
        svc.find_user(2);
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn missing_users_are_not_cached() {
        let (svc, stats) = service();
        assert_eq!(svc.find_user(99), None);
        assert_eq!(svc.find_user(99), None);
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_forces_a_new_query() {
        let (svc, stats) = service();
        svc.find_user(1);
        svc.find_user(2);
        svc.invalidate(1);
        assert_eq!(svc.find_user(1), user(1, "alice"));
        assert_eq!(svc.find_user(2), user(2, "bob"));
        assert_eq!(stats.queries(), 3);
    }

    #[test]
    fn invalidate_uncached_id_is_harmless() {
        let (svc, stats) = service();
        svc.invalidate(42);
        assert_eq!(svc.find_user(1), user(1, "alice"));
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_lookups_of_same_user_query_once() {
        let (svc, stats) = service();
        let threads = 16;
        let barrier = Barrier::new(threads);
        thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    barrier.wait();
                    assert_eq!(svc.find_user(1), user(1, "alice"));
                });
            }
        });
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_lookups_of_different_users() {
        let (svc, stats) = service();
        let svc = Arc::new(svc);
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let svc = Arc::clone(&svc);
                thread::spawn(move || {
                    for _ in 0..50 {
                        let id = 1 + (i % 3);
                        let expected = match id {
                            1 => user(1, "alice"),
                            2 => user(2, "bob"),
                            _ => None,
                        };
                        assert_eq!(svc.find_user(id), expected);
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        // Users 1 and 2 are fetched once each. Id 3 doesn't exist, so it is never cached:
        // each lookup queries, except that lookups overlapping in time share one query.
        let misses = (0..8).filter(|i| i % 3 == 2).count() * 50;
        assert!(stats.queries() >= 2 + 50);
        assert!(stats.queries() <= 2 + misses);
    }

    #[test]
    fn concurrent_lookups_and_invalidations_stay_correct() {
        let (svc, stats) = service();
        thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    for _ in 0..50 {
                        assert_eq!(svc.find_user(1), user(1, "alice"));
                    }
                });
            }
            s.spawn(|| {
                for _ in 0..50 {
                    svc.invalidate(1);
                    thread::yield_now();
                }
            });
        });
        // After the dust settles the cache works normally again.
        svc.invalidate(1);
        let before = stats.queries();
        svc.find_user(1);
        svc.find_user(1);
        assert_eq!(stats.queries(), before + 1);
    }
}
