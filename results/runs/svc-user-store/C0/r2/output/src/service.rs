//! A caching, thread-safe user lookup service.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use crate::db::{ConnectionPool, UserRecord};

/// Looks up users, caching the ones it has already fetched.
///
/// `UserService` is `Send + Sync`; share one instance between threads (for example in an
/// `Arc`). Concurrency behaviour:
///
/// * The cache lock is never held while a query runs, so a slow query for one user does not
///   block lookups of other users.
/// * Concurrent lookups of the same uncached user are coalesced: one thread queries the
///   database and the others wait for its result instead of issuing duplicate queries.
/// * [`invalidate`](Self::invalidate) also cancels caching of any query for that user that is
///   already in flight, so a result read before the invalidation is never cached after it.
///
/// Only users that exist are cached. A lookup that returns `None` is not remembered, so a user
/// created later is found by the next lookup.
#[derive(Debug)]
pub struct UserService {
    pool: ConnectionPool,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    cache: HashMap<u64, UserRecord>,
    in_flight: HashMap<u64, Arc<Flight>>,
}

/// A query in progress that other threads can wait on.
#[derive(Debug, Default)]
struct Flight {
    outcome: Mutex<Outcome>,
    done: Condvar,
}

#[derive(Debug, Default)]
enum Outcome {
    #[default]
    Pending,
    Done(Option<UserRecord>),
    /// The querying thread panicked; waiters should retry.
    Abandoned,
}

/// Locks a mutex, ignoring poisoning. No critical section in this module can leave the
/// protected data in an inconsistent state, so a poisoned lock is still safe to use.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl UserService {
    /// Creates a service that queries through `pool`.
    pub fn new(pool: ConnectionPool) -> Self {
        Self { pool, state: Mutex::new(State::default()) }
    }

    /// Returns the user with the given id, or `None` if there is no such user.
    ///
    /// Served from the cache when possible; otherwise queries the database and caches the
    /// result.
    pub fn find_user(&self, id: u64) -> Option<UserRecord> {
        self.find_with(id, || self.pool.get().fetch_user(id))
    }

    /// Drops the user from the cache so the next lookup queries the database again.
    pub fn invalidate(&self, id: u64) {
        let mut state = lock(&self.state);
        state.cache.remove(&id);
        // Detach any in-flight query so its (possibly stale) result is not cached. Threads
        // already waiting on it still receive its result; new lookups start a fresh query.
        state.in_flight.remove(&id);
    }

    fn find_with(&self, id: u64, fetch: impl Fn() -> Option<UserRecord>) -> Option<UserRecord> {
        loop {
            let flight = {
                let mut state = lock(&self.state);
                if let Some(user) = state.cache.get(&id) {
                    return Some(user.clone());
                }
                match state.in_flight.get(&id) {
                    Some(flight) => Arc::clone(flight),
                    None => {
                        let flight = Arc::new(Flight::default());
                        state.in_flight.insert(id, Arc::clone(&flight));
                        drop(state);
                        return self.lead(id, flight, &fetch);
                    }
                }
            };

            // Another thread is querying this user; wait for its result.
            let mut outcome = lock(&flight.outcome);
            loop {
                match &*outcome {
                    Outcome::Pending => {
                        outcome = flight.done.wait(outcome).unwrap_or_else(|e| e.into_inner());
                    }
                    Outcome::Done(user) => return user.clone(),
                    Outcome::Abandoned => break, // retry from the top
                }
            }
        }
    }

    /// Runs the query for `id` on behalf of `flight` and publishes the result.
    fn lead(
        &self,
        id: u64,
        flight: Arc<Flight>,
        fetch: &impl Fn() -> Option<UserRecord>,
    ) -> Option<UserRecord> {
        // If `fetch` panics, this guard unregisters the flight and wakes waiters so they retry
        // rather than blocking forever.
        struct Guard<'a> {
            service: &'a UserService,
            id: u64,
            flight: &'a Arc<Flight>,
            result: Option<Option<UserRecord>>,
        }
        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                {
                    let mut state = lock(&self.service.state);
                    // Only touch the maps if `invalidate` hasn't detached this flight.
                    if state.in_flight.get(&self.id).is_some_and(|f| Arc::ptr_eq(f, self.flight))
                    {
                        state.in_flight.remove(&self.id);
                        if let Some(Some(user)) = &self.result {
                            state.cache.insert(self.id, user.clone());
                        }
                    }
                }
                *lock(&self.flight.outcome) = match self.result.take() {
                    Some(user) => Outcome::Done(user),
                    None => Outcome::Abandoned,
                };
                self.flight.done.notify_all();
            }
        }

        let mut guard = Guard { service: self, id, flight: &flight, result: None };
        let user = fetch();
        guard.result = Some(user.clone());
        user
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    fn service() -> (UserService, crate::db::PoolStats) {
        let (pool, stats) =
            ConnectionPool::open([(1, "alice".to_string()), (2, "bob".to_string())]);
        (UserService::new(pool), stats)
    }

    fn user(id: u64, name: &str) -> UserRecord {
        UserRecord { id, name: name.to_string() }
    }

    #[test]
    fn is_send_and_sync() {
        fn assert<T: Send + Sync>() {}
        assert::<UserService>();
    }

    #[test]
    fn finds_existing_user() {
        let (svc, _) = service();
        assert_eq!(svc.find_user(1), Some(user(1, "alice")));
        assert_eq!(svc.find_user(2), Some(user(2, "bob")));
    }

    #[test]
    fn missing_user_is_none_and_not_cached() {
        let (svc, stats) = service();
        assert_eq!(svc.find_user(99), None);
        assert_eq!(svc.find_user(99), None);
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn repeated_lookups_hit_cache() {
        let (svc, stats) = service();
        for _ in 0..5 {
            assert_eq!(svc.find_user(1), Some(user(1, "alice")));
        }
        assert_eq!(stats.queries(), 1);
        svc.find_user(2);
        assert_eq!(stats.queries(), 2);
    }

    #[test]
    fn invalidate_forces_requery_of_that_user_only() {
        let (svc, stats) = service();
        svc.find_user(1);
        svc.find_user(2);
        svc.invalidate(1);
        assert_eq!(svc.find_user(1), Some(user(1, "alice")));
        assert_eq!(svc.find_user(2), Some(user(2, "bob")));
        assert_eq!(stats.queries(), 3);
        svc.invalidate(42); // invalidating an uncached id is a no-op
    }

    #[test]
    fn concurrent_lookups_of_same_user_query_once() {
        let (svc, stats) = service();
        let svc = Arc::new(svc);
        let barrier = Arc::new(Barrier::new(16));
        let handles: Vec<_> = (0..16)
            .map(|_| {
                let (svc, barrier) = (Arc::clone(&svc), Arc::clone(&barrier));
                thread::spawn(move || {
                    barrier.wait();
                    svc.find_user(1)
                })
            })
            .collect();
        for h in handles {
            assert_eq!(h.join().unwrap(), Some(user(1, "alice")));
        }
        assert_eq!(stats.queries(), 1);
    }

    #[test]
    fn concurrent_mixed_workload() {
        let (svc, stats) = service();
        let svc = Arc::new(svc);
        let handles: Vec<_> = (0..8)
            .map(|t| {
                let svc = Arc::clone(&svc);
                thread::spawn(move || {
                    for i in 0..50u64 {
                        let id = (i + t) % 3 + 1; // 1, 2, or missing 3
                        let found = svc.find_user(id);
                        match id {
                            1 => assert_eq!(found, Some(user(1, "alice"))),
                            2 => assert_eq!(found, Some(user(2, "bob"))),
                            _ => assert_eq!(found, None),
                        }
                        if i % 10 == 0 {
                            svc.invalidate(id);
                        }
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert!(stats.queries() < 8 * 50);
    }

    #[test]
    fn slow_query_does_not_block_other_users() {
        let (svc, _) = service();
        let svc = Arc::new(svc);
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let release_rx = Mutex::new(release_rx);

        let slow = {
            let svc = Arc::clone(&svc);
            thread::spawn(move || {
                svc.find_with(1, || {
                    started_tx.send(()).unwrap();
                    lock(&release_rx).recv().unwrap();
                    Some(user(1, "alice"))
                })
            })
        };
        started_rx.recv().unwrap();
        // While user 1's query is blocked, user 2 can still be looked up.
        assert_eq!(svc.find_user(2), Some(user(2, "bob")));
        release_tx.send(()).unwrap();
        assert_eq!(slow.join().unwrap(), Some(user(1, "alice")));
    }

    #[test]
    fn invalidate_during_in_flight_query_prevents_stale_caching() {
        let (svc, _) = service();
        let svc = Arc::new(svc);
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let release_rx = Mutex::new(release_rx);

        let stale = {
            let svc = Arc::clone(&svc);
            thread::spawn(move || {
                svc.find_with(1, || {
                    started_tx.send(()).unwrap();
                    lock(&release_rx).recv().unwrap();
                    Some(user(1, "old name"))
                })
            })
        };
        started_rx.recv().unwrap();
        svc.invalidate(1); // e.g. the user was renamed while the old row was being read
        release_tx.send(()).unwrap();
        assert_eq!(stale.join().unwrap(), Some(user(1, "old name")));

        // The stale value must not have been cached.
        let fresh_queries = AtomicUsize::new(0);
        let found = svc.find_with(1, || {
            fresh_queries.fetch_add(1, Ordering::SeqCst);
            Some(user(1, "new name"))
        });
        assert_eq!(found, Some(user(1, "new name")));
        assert_eq!(fresh_queries.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn panicking_query_does_not_strand_waiters() {
        let (svc, _) = service();
        let svc = Arc::new(svc);
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let release_rx = Mutex::new(release_rx);

        let leader = {
            let svc = Arc::clone(&svc);
            thread::spawn(move || {
                svc.find_with(1, || {
                    started_tx.send(()).unwrap();
                    lock(&release_rx).recv().unwrap();
                    panic!("connection lost");
                })
            })
        };
        started_rx.recv().unwrap();
        let waiter = {
            let svc = Arc::clone(&svc);
            thread::spawn(move || svc.find_user(1))
        };
        thread::sleep(Duration::from_millis(20)); // let the waiter join the flight
        release_tx.send(()).unwrap();
        assert!(leader.join().is_err());
        // The waiter retries with its own query instead of hanging.
        assert_eq!(waiter.join().unwrap(), Some(user(1, "alice")));
        assert_eq!(svc.find_user(1), Some(user(1, "alice")));
    }
}
