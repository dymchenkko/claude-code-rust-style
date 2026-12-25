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
fn service_is_shareable_across_threads() {
    fn assert_send_sync<T: Send + Sync + Clone + 'static>() {}
    assert_send_sync::<UserService>();
}

#[test]
fn repeated_lookup_is_served_from_cache() {
    let (users, stats) = service();
    assert_eq!(users.find_user(1), Some(ada()));
    assert_eq!(users.find_user(1), Some(ada()));
    assert_eq!(stats.queries(), 1);
}

#[test]
fn different_users_are_cached_independently() {
    let (users, stats) = service();
    assert_eq!(users.find_user(1), Some(ada()));
    assert_eq!(users.find_user(2).map(|u| u.name), Some("Grace".to_string()));
    users.find_user(1);
    users.find_user(2);
    assert_eq!(stats.queries(), 2);
}

#[test]
fn missing_user_returns_none_and_is_not_cached() {
    let (users, stats) = service();
    assert_eq!(users.find_user(99), None);
    assert_eq!(users.find_user(99), None);
    assert_eq!(stats.queries(), 2);
}

#[test]
fn invalidate_forces_requery_of_that_user_only() {
    let (users, stats) = service();
    users.find_user(1);
    users.find_user(2);
    users.invalidate(1);

    assert_eq!(users.find_user(1), Some(ada()));
    assert_eq!(stats.queries(), 3);
    users.find_user(2);
    assert_eq!(stats.queries(), 3);
}

#[test]
fn invalidate_unknown_id_is_harmless() {
    let (users, stats) = service();
    users.invalidate(42);
    assert_eq!(users.find_user(1), Some(ada()));
    assert_eq!(stats.queries(), 1);
}

#[test]
fn clones_share_the_cache() {
    let (users, stats) = service();
    let other = users.clone();
    users.find_user(1);
    assert_eq!(other.find_user(1), Some(ada()));
    assert_eq!(stats.queries(), 1);

    other.invalidate(1);
    users.find_user(1);
    assert_eq!(stats.queries(), 2);
}

#[test]
fn concurrent_lookups_of_same_user_share_one_query() {
    const THREADS: usize = 32;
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
fn concurrent_mixed_workload_returns_correct_results() {
    const THREADS: usize = 16;
    let (users, _stats) = service();
    let barrier = Barrier::new(THREADS);

    thread::scope(|s| {
        for t in 0..THREADS {
            let users = users.clone();
            let barrier = &barrier;
            s.spawn(move || {
                barrier.wait();
                for i in 0..50 {
                    if (t + i) % 7 == 0 {
                        users.invalidate(1);
                    }
                    assert_eq!(users.find_user(1), Some(ada()));
                    assert_eq!(users.find_user(2).map(|u| u.id), Some(2));
                    assert_eq!(users.find_user(3), None);
                }
            });
        }
    });
}
