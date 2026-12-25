//! Cached, thread-safe user lookups.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use crate::db::{ConnectionPool, UserRecord};

/// Looks up users, caching every user it has fetched.
///
/// `UserService` is cheap to [`Clone`]: clones share the same connection pool
/// and the same cache, so the usual pattern is to create one at startup and
/// hand a clone to each request handler. It is [`Send`] and [`Sync`], so it can
/// also be shared by reference (for example inside an `Arc` or a `static`).
///
/// # Caching behavior
///
/// - Users that exist are cached until [`invalidate`](Self::invalidate) is
///   called for them. The cache is unbounded.
/// - Lookups of missing users are *not* cached, so a user created later is
///   found by the next lookup.
/// - Concurrent lookups of the same uncached user share a single database
///   query instead of each running their own.
/// - The cache lock is never held while a query runs, so slow queries for one
///   user do not block lookups of other users.
///
/// # Examples
///
/// ```
/// use std::thread;
/// use userstore::UserService;
/// use userstore::db::ConnectionPool;
///
/// let (pool, _stats) = ConnectionPool::open([(7, "Grace".to_string())]);
/// let users = UserService::new(pool);
///
/// let handlers: Vec<_> = (0..4)
///     .map(|_| {
///         let users = users.clone();
///         thread::spawn(move || users.find_user(7))
///     })
///     .collect();
/// for handler in handlers {
///     assert_eq!(handler.join().unwrap().unwrap().name, "Grace");
/// }
/// ```
#[derive(Debug, Clone)]
pub struct UserService {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    pool: ConnectionPool,
    slots: Mutex<HashMap<u64, Slot>>,
}

/// Cache state for one user id. Ids with no slot are neither cached nor loading.
#[derive(Debug)]
enum Slot {
    Ready(UserRecord),
    Loading(Arc<Load>),
}

/// An in-flight query that other lookups of the same id can wait on.
#[derive(Debug, Default)]
struct Load {
    outcome: Mutex<Outcome>,
    done: Condvar,
}

#[derive(Debug, Default, Clone)]
enum Outcome {
    #[default]
    Pending,
    Finished(Option<UserRecord>),
    /// The loading thread panicked; waiters should retry.
    Abandoned,
}

impl UserService {
    /// Creates a service that queries `pool` and starts with an empty cache.
    #[must_use]
    pub fn new(pool: ConnectionPool) -> Self {
        Self {
            inner: Arc::new(Inner {
                pool,
                slots: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// Returns the user with the given `id`, or `None` if there is no such user.
    ///
    /// Cached users are returned without querying the database. Otherwise the
    /// database is queried (or, if another thread is already querying this
    /// `id`, its result is awaited) and a found user is added to the cache.
    #[must_use]
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        loop {
            let load = {
                let mut slots = self.inner.lock_slots();
                match slots.get(&id) {
                    Some(Slot::Ready(user)) => return Some(user.clone()),
                    Some(Slot::Loading(load)) => Arc::clone(load),
                    None => {
                        let load = Arc::new(Load::default());
                        slots.insert(id, Slot::Loading(Arc::clone(&load)));
                        drop(slots);
                        return self.run_load(id, load);
                    }
                }
            };
            match load.wait() {
                Outcome::Finished(user) => return user,
                // The thread running the query panicked; try again ourselves.
                Outcome::Abandoned | Outcome::Pending => {}
            }
        }
    }

    /// Removes the user with the given `id` from the cache.
    ///
    /// The next [`find_user`](Self::find_user) for this `id` queries the
    /// database again. If a query for this `id` is in flight, its result is
    /// still returned to the lookups already waiting on it, but it is not
    /// cached. Invalidating an id that is not cached does nothing.
    pub fn invalidate(&self, id: u64) {
        self.inner.lock_slots().remove(&id);
    }

    /// Queries the database for `id`; the caller has already installed `load`.
    fn run_load(&self, id: u64, load: Arc<Load>) -> Option<UserRecord> {
        let guard = LoadGuard {
            inner: &self.inner,
            id,
            load: Some(load),
        };
        let user = self.inner.pool.get().fetch_user(id);
        guard.complete(user.clone());
        user
    }
}

impl Inner {
    fn lock_slots(&self) -> MutexGuard<'_, HashMap<u64, Slot>> {
        // No code panics while holding this lock with the map in an
        // inconsistent state, so a poisoned lock still holds valid data.
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Replaces the slot for `id` with `replacement` if it still holds `load`.
    ///
    /// If the slot was invalidated (or replaced) while `load` was running, it
    /// is left alone so a stale result is never cached.
    fn settle(&self, id: u64, load: &Arc<Load>, replacement: Option<Slot>) {
        let mut slots = self.lock_slots();
        let is_current = matches!(slots.get(&id), Some(Slot::Loading(l)) if Arc::ptr_eq(l, load));
        if is_current {
            match replacement {
                Some(slot) => slots.insert(id, slot),
                None => slots.remove(&id),
            };
        }
    }
}

impl Load {
    fn lock_outcome(&self) -> MutexGuard<'_, Outcome> {
        self.outcome.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn finish(&self, outcome: Outcome) {
        *self.lock_outcome() = outcome;
        self.done.notify_all();
    }

    /// Blocks until the load finishes or is abandoned.
    fn wait(&self) -> Outcome {
        let outcome = self.lock_outcome();
        let outcome = self
            .done
            .wait_while(outcome, |o| matches!(o, Outcome::Pending))
            .unwrap_or_else(PoisonError::into_inner);
        outcome.clone()
    }
}

/// Publishes the result of a load, or marks it abandoned if dropped without
/// completing (i.e. the query panicked), so waiters never block forever.
struct LoadGuard<'a> {
    inner: &'a Inner,
    id: u64,
    load: Option<Arc<Load>>,
}

impl LoadGuard<'_> {
    fn complete(mut self, user: Option<UserRecord>) {
        let Some(load) = self.load.take() else { return };
        self.inner
            .settle(self.id, &load, user.clone().map(Slot::Ready));
        load.finish(Outcome::Finished(user));
    }
}

impl Drop for LoadGuard<'_> {
    fn drop(&mut self) {
        if let Some(load) = self.load.take() {
            self.inner.settle(self.id, &load, None);
            load.finish(Outcome::Abandoned);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::PoolStats;
    use std::sync::Barrier;
    use std::thread;

    fn service(rows: &[(u64, &str)]) -> (UserService, PoolStats) {
        let (pool, stats) = ConnectionPool::open(rows.iter().map(|&(id, n)| (id, n.to_string())));
        (UserService::new(pool), stats)
    }

    fn user(id: u64, name: &str) -> UserRecord {
        UserRecord {
            id,
            name: name.to_string(),
        }
    }

    #[test]
    fn service_is_send_sync_and_clone() {
        fn assert_traits<T: Send + Sync + Clone + 'static>() {}
        assert_traits::<UserService>();
    }

    #[test]
    fn finds_existing_user() {
        let (users, _) = service(&[(1, "Ada"), (2, "Grace")]);
        assert_eq!(users.find_user(1), Some(user(1, "Ada")));
        assert_eq!(users.find_user(2), Some(user(2, "Grace")));
    }

    #[test]
    fn missing_user_is_none() {
        let (users, _) = service(&[(1, "Ada")]);
        assert_eq!(users.find_user(99), None);
    }

    #[test]
    fn repeated_lookups_are_served_from_cache() {
        let (users, stats) = service(&[(1, "Ada")]);
        for _ in 0..5 {
            assert_eq!(users.find_user(1), Some(user(1, "Ada")));
        }
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn missing_users_are_not_cached() {
        let (users, stats) = service(&[]);
        assert_eq!(users.find_user(5), None);
        assert_eq!(users.find_user(5), None);
        assert_eq!(stats.queries(), 2);
        assert!(users.inner.lock_slots().is_empty());
    }

    #[test]
    fn invalidate_forces_requery_of_that_user_only() {
        let (users, stats) = service(&[(1, "Ada"), (2, "Grace")]);
        let _ = users.find_user(1);
        let _ = users.find_user(2);
        assert_eq!(stats.queries(), 2);

        users.invalidate(1);
        assert_eq!(users.find_user(1), Some(user(1, "Ada")));
        assert_eq!(stats.queries(), 3);
        assert_eq!(users.find_user(2), Some(user(2, "Grace")));
        assert_eq!(stats.queries(), 3);
    }

    #[test]
    fn invalidate_unknown_id_is_noop() {
        let (users, stats) = service(&[(1, "Ada")]);
        users.invalidate(42);
        let _ = users.find_user(1);
        users.invalidate(42);
        let _ = users.find_user(1);
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn clones_share_cache() {
        let (users, stats) = service(&[(1, "Ada")]);
        let other = users.clone();
        let _ = users.find_user(1);
        assert_eq!(other.find_user(1), Some(user(1, "Ada")));
        assert_eq!(stats.queries(), 1);
        other.invalidate(1);
        let _ = users.find_user(1);
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn concurrent_lookups_of_same_user_query_once() {
        const THREADS: usize = 32;
        let (users, stats) = service(&[(1, "Ada")]);
        let barrier = Arc::new(Barrier::new(THREADS));
        let handles: Vec<_> = (0..THREADS)
            .map(|_| {
                let (users, barrier) = (users.clone(), Arc::clone(&barrier));
                thread::spawn(move || {
                    barrier.wait();
                    users.find_user(1)
                })
            })
            .collect();
        for handle in handles {
            assert_eq!(handle.join().unwrap(), Some(user(1, "Ada")));
        }
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_lookups_of_many_users() {
        const THREADS: usize = 16;
        const IDS: usize = 20;
        const ROUNDS: usize = 3;
        let rows: Vec<_> = (0..IDS as u64)
            .map(|id| (id, format!("user{id}")))
            .collect();
        let (pool, stats) = ConnectionPool::open(rows);
        let users = UserService::new(pool);
        let barrier = Arc::new(Barrier::new(THREADS));
        let handles: Vec<_> = (0..THREADS)
            .map(|t| {
                let (users, barrier) = (users.clone(), Arc::clone(&barrier));
                thread::spawn(move || {
                    barrier.wait();
                    for i in 0..IDS * ROUNDS {
                        // Cycles through every id plus one missing id.
                        let id = ((i + t) % (IDS + 1)) as u64;
                        let found = users.find_user(id);
                        if id < IDS as u64 {
                            assert_eq!(found, Some(user(id, &format!("user{id}"))));
                        } else {
                            assert_eq!(found, None);
                        }
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        // Each existing user is queried exactly once; only the missing id is
        // queried repeatedly (at most ROUNDS + 1 times per thread).
        let max_queries = IDS + THREADS * (ROUNDS + 1);
        assert!(
            stats.queries() <= max_queries,
            "unexpected query count {}",
            stats.queries()
        );
        for id in 0..IDS as u64 {
            assert!(matches!(
                users.inner.lock_slots().get(&id),
                Some(Slot::Ready(_))
            ));
        }
    }

    #[test]
    fn invalidate_during_in_flight_query_does_not_cache_stale_result() {
        let (users, _) = service(&[]);
        let load = Arc::new(Load::default());
        users
            .inner
            .lock_slots()
            .insert(7, Slot::Loading(Arc::clone(&load)));
        let guard = LoadGuard {
            inner: &users.inner,
            id: 7,
            load: Some(Arc::clone(&load)),
        };

        users.invalidate(7); // arrives while the query is running

        guard.complete(Some(user(7, "stale")));
        assert!(users.inner.lock_slots().get(&7).is_none());
        // Lookups that were already waiting still get the result.
        assert!(matches!(load.wait(), Outcome::Finished(Some(u)) if u.name == "stale"));
    }

    #[test]
    fn abandoned_load_releases_waiters_and_clears_slot() {
        let (users, stats) = service(&[(3, "Linus")]);
        let load = Arc::new(Load::default());
        users
            .inner
            .lock_slots()
            .insert(3, Slot::Loading(Arc::clone(&load)));

        let waiter = {
            let users = users.clone();
            thread::spawn(move || users.find_user(3))
        };
        // Simulate the loading thread panicking mid-query.
        drop(LoadGuard {
            inner: &users.inner,
            id: 3,
            load: Some(load),
        });

        assert_eq!(waiter.join().unwrap(), Some(user(3, "Linus")));
        assert_eq!(stats.queries(), 1);
    }
}
