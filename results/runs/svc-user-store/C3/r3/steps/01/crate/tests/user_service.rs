use std::sync::Barrier;
use std::thread;

use userstore::UserService;
use userstore::db::{ConnectionPool, PoolStats, UserRecord};

fn service() -> (UserService, PoolStats) {
    let (pool, stats) = ConnectionPool::open([(1, "ada".to_string()), (2, "grace".to_string())]);
    (UserService::new(pool), stats)
}

fn user(id: u64, name: &str) -> Option<UserRecord> {
    Some(UserRecord { id, name: name.to_string() })
}

#[test]
fn service_can_be_shared_across_threads() {
    fn assert_shareable<T: Send + Sync + Clone + 'static>() {}
    assert_shareable::<UserService>();
}

#[test]
fn finds_existing_and_missing_users() {
    let (users, _) = service();
    assert_eq!(users.find_user(1), user(1, "ada"));
    assert_eq!(users.find_user(2), user(2, "grace"));
    assert_eq!(users.find_user(3), None);
}

#[test]
fn repeated_lookup_is_served_from_cache() {
    let (users, stats) = service();
    for _ in 0..5 {
        assert_eq!(users.find_user(1), user(1, "ada"));
    }
    assert_eq!(stats.queries(), 1);
}

#[test]
fn clones_share_the_cache() {
    let (users, stats) = service();
    let other = users.clone();
    assert_eq!(users.find_user(1), user(1, "ada"));
    assert_eq!(other.find_user(1), user(1, "ada"));
    assert_eq!(stats.queries(), 1);
}

#[test]
fn missing_users_are_not_cached() {
    let (users, stats) = service();
    assert_eq!(users.find_user(3), None);
    assert_eq!(users.find_user(3), None);
    assert_eq!(stats.queries(), 2);
}

#[test]
fn invalidate_forces_a_new_query_for_that_user_only() {
    let (users, stats) = service();
    let _ = users.find_user(1);
    let _ = users.find_user(2);
    assert_eq!(stats.queries(), 2);

    users.invalidate(1);
    assert_eq!(users.find_user(1), user(1, "ada"));
    assert_eq!(users.find_user(2), user(2, "grace"));
    assert_eq!(stats.queries(), 3);

    assert_eq!(users.find_user(1), user(1, "ada"));
    assert_eq!(stats.queries(), 3);
}

#[test]
fn invalidating_uncached_user_is_harmless() {
    let (users, stats) = service();
    users.invalidate(42);
    assert_eq!(users.find_user(1), user(1, "ada"));
    assert_eq!(stats.queries(), 1);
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
                assert_eq!(users.find_user(1), user(1, "ada"));
            });
        }
    });

    assert_eq!(stats.queries(), 1);
}

#[test]
fn concurrent_mixed_lookups_and_invalidations_stay_consistent() {
    const THREADS: u64 = 8;
    let (users, _) = service();

    thread::scope(|s| {
        for t in 0..THREADS {
            let users = &users;
            s.spawn(move || {
                for i in 0..50 {
                    let id = (t + i) % 3 + 1;
                    let expected = match id {
                        1 => user(1, "ada"),
                        2 => user(2, "grace"),
                        _ => None,
                    };
                    assert_eq!(users.find_user(id), expected);
                    if i % 7 == 0 {
                        users.invalidate(id);
                    }
                }
            });
        }
    });

    assert_eq!(users.find_user(1), user(1, "ada"));
}

#[test]
fn debug_reports_cached_count() {
    let (users, _) = service();
    let _ = users.find_user(1);
    let _ = users.find_user(3);
    let rendered = format!("{users:?}");
    assert!(rendered.contains("UserService"));
    assert!(rendered.contains("cached_users: 1"));
}
