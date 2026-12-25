use std::sync::Barrier;
use std::thread;

use userstore::UserService;
use userstore::db::{ConnectionPool, PoolStats, UserRecord};

fn service() -> (UserService, PoolStats) {
    let (pool, stats) = ConnectionPool::open([(1, "Ada".to_string()), (2, "Grace".to_string())]);
    (UserService::new(pool), stats)
}

fn ada() -> UserRecord {
    UserRecord { id: 1, name: "Ada".to_string() }
}

#[test]
fn repeated_lookup_queries_once() {
    let (users, stats) = service();
    assert_eq!(users.find_user(1), Some(ada()));
    assert_eq!(users.find_user(1), Some(ada()));
    assert_eq!(users.find_user(1), Some(ada()));
    assert_eq!(stats.queries(), 1);
}

#[test]
fn different_users_are_cached_independently() {
    let (users, stats) = service();
    assert_eq!(users.find_user(1), Some(ada()));
    assert_eq!(users.find_user(2).map(|u| u.name), Some("Grace".to_string()));
    assert_eq!(users.find_user(1), Some(ada()));
    assert_eq!(stats.queries(), 2);
}

#[test]
fn missing_user_is_none_and_not_cached() {
    let (users, stats) = service();
    assert_eq!(users.find_user(99), None);
    assert_eq!(users.find_user(99), None);
    assert_eq!(stats.queries(), 2);
}

#[test]
fn invalidate_forces_requery() {
    let (users, stats) = service();
    assert!(users.find_user(1).is_some());
    users.invalidate(1);
    assert_eq!(users.find_user(1), Some(ada()));
    assert_eq!(stats.queries(), 2);
    assert_eq!(users.find_user(1), Some(ada()));
    assert_eq!(stats.queries(), 2);
}

#[test]
fn invalidate_only_affects_given_user() {
    let (users, stats) = service();
    assert!(users.find_user(1).is_some());
    assert!(users.find_user(2).is_some());
    users.invalidate(2);
    assert!(users.find_user(1).is_some());
    assert_eq!(stats.queries(), 2);
}

#[test]
fn invalidate_uncached_user_is_noop() {
    let (users, stats) = service();
    users.invalidate(1);
    users.invalidate(99);
    assert_eq!(users.find_user(1), Some(ada()));
    assert_eq!(stats.queries(), 1);
}

#[test]
fn clones_share_cache() {
    let (users, stats) = service();
    let other = users.clone();
    assert!(users.find_user(1).is_some());
    assert_eq!(other.find_user(1), Some(ada()));
    assert_eq!(stats.queries(), 1);

    other.invalidate(1);
    assert!(users.find_user(1).is_some());
    assert_eq!(stats.queries(), 2);
}

#[test]
fn service_is_send_and_sync() {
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
                assert_eq!(users.find_user(1), Some(ada()));
            });
        }
    });

    assert_eq!(stats.queries(), 1);
}

#[test]
fn concurrent_mixed_workload_stays_consistent() {
    const THREADS: u64 = 8;
    const ROUNDS: u64 = 50;
    let (users, stats) = service();

    thread::scope(|s| {
        for t in 0..THREADS {
            let users = &users;
            s.spawn(move || {
                for i in 0..ROUNDS {
                    let id = (t + i) % 3; // ids 0 (missing), 1, 2
                    if i % 7 == 0 {
                        users.invalidate(id);
                    }
                    let found = users.find_user(id);
                    assert_eq!(found.is_some(), id != 0);
                    if let Some(user) = found {
                        assert_eq!(user.id, id);
                    }
                }
            });
        }
    });

    // After the dust settles, the cache still serves hits without querying.
    assert!(users.find_user(1).is_some());
    let before = stats.queries();
    assert!(users.find_user(1).is_some());
    assert_eq!(stats.queries(), before);
}
