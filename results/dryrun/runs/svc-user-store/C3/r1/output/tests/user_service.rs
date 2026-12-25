//! Behavior of `UserService` caching, including under concurrent use.

use std::sync::Barrier;
use std::thread;

use userstore::UserService;
use userstore::db::{ConnectionPool, PoolStats, UserRecord};

fn service() -> (UserService, PoolStats) {
    let (pool, stats) = ConnectionPool::open([(1, "ada".to_string()), (2, "grace".to_string())]);
    (UserService::new(pool), stats)
}

fn user(id: u64, name: &str) -> UserRecord {
    UserRecord {
        id,
        name: name.to_string(),
    }
}

#[test]
fn finds_existing_user() {
    let (users, _) = service();
    assert_eq!(users.find_user(1), Some(user(1, "ada")));
    assert_eq!(users.find_user(2), Some(user(2, "grace")));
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
        assert_eq!(users.find_user(1), Some(user(1, "ada")));
    }
    assert_eq!(stats.queries(), 1);
}

#[test]
fn missing_users_are_not_cached() {
    let (users, stats) = service();
    users.find_user(99);
    users.find_user(99);
    assert_eq!(stats.queries(), 2);
}

#[test]
fn invalidate_forces_requery_of_that_user_only() {
    let (users, stats) = service();
    users.find_user(1);
    users.find_user(2);
    assert_eq!(stats.queries(), 2);

    users.invalidate(1);
    assert_eq!(users.find_user(1), Some(user(1, "ada")));
    assert_eq!(stats.queries(), 3);

    users.find_user(1);
    users.find_user(2);
    assert_eq!(stats.queries(), 3);
}

#[test]
fn invalidate_of_uncached_user_is_noop() {
    let (users, stats) = service();
    users.invalidate(42);
    users.find_user(1);
    assert_eq!(stats.queries(), 1);
}

#[test]
fn clones_share_one_cache() {
    let (users, stats) = service();
    let other = users.clone();
    users.find_user(1);
    other.find_user(1);
    assert_eq!(stats.queries(), 1);

    other.invalidate(1);
    users.find_user(1);
    assert_eq!(stats.queries(), 2);
}

#[test]
fn is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<UserService>();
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
                assert_eq!(users.find_user(1), Some(user(1, "ada")));
            });
        }
    });
    assert_eq!(stats.queries(), 1);
}

#[test]
fn concurrent_lookups_of_many_users_query_each_once() {
    const THREADS: usize = 8;
    const IDS: usize = 50;
    let rows = (0..IDS as u64).map(|id| (id, format!("user{id}")));
    let (pool, stats) = ConnectionPool::open(rows);
    let users = UserService::new(pool);
    let barrier = Barrier::new(THREADS);

    thread::scope(|s| {
        for t in 0..THREADS {
            let (users, barrier) = (&users, &barrier);
            s.spawn(move || {
                barrier.wait();
                // Each thread walks the ids from a different starting point.
                for i in 0..IDS as u64 {
                    let id = (i + t as u64 * 7) % IDS as u64;
                    assert_eq!(users.find_user(id), Some(user(id, &format!("user{id}"))));
                }
            });
        }
    });
    assert_eq!(stats.queries(), IDS);
}

#[test]
fn concurrent_lookups_and_invalidations_stay_correct() {
    const THREADS: usize = 8;
    let (users, stats) = service();
    let barrier = Barrier::new(THREADS);

    thread::scope(|s| {
        for t in 0..THREADS {
            let (users, barrier) = (&users, &barrier);
            s.spawn(move || {
                barrier.wait();
                for _ in 0..100 {
                    if t % 2 == 0 {
                        users.invalidate(1);
                    }
                    assert_eq!(users.find_user(1), Some(user(1, "ada")));
                    assert_eq!(users.find_user(99), None);
                }
            });
        }
    });

    // After the dust settles the cache still works.
    let before = stats.queries();
    users.find_user(1);
    users.find_user(1);
    assert!(stats.queries() - before <= 1);
}
