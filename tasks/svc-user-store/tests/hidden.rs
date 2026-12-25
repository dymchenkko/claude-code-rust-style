#[macro_use]
mod support;

use userstore::UserService;
use userstore::db::ConnectionPool;

fn rows() -> Vec<(u64, String)> {
    vec![(1, "ada".to_string()), (2, "grace".to_string())]
}

#[test]
fn finds_users_and_misses() {
    let (pool, _stats) = ConnectionPool::open(rows());
    let svc = v!(UserService::new(pool));
    assert_eq!(svc.find_user(1).map(|u| u.name), Some("ada".to_string()));
    assert_eq!(svc.find_user(2).map(|u| u.id), Some(2));
    assert!(svc.find_user(99).is_none());
}

#[test]
fn repeated_lookups_are_cached() {
    let (pool, stats) = ConnectionPool::open(rows());
    let svc = v!(UserService::new(pool));
    for _ in 0..5 {
        assert!(svc.find_user(1).is_some());
    }
    assert_eq!(stats.queries(), 1);
}

#[test]
fn invalidate_forces_a_new_query() {
    let (pool, stats) = ConnectionPool::open(rows());
    let svc = v!(UserService::new(pool));
    svc.find_user(1);
    svc.invalidate(1);
    svc.find_user(1);
    assert_eq!(stats.queries(), 2);
}

#[test]
fn shared_across_threads() {
    let (pool, stats) = ConnectionPool::open(rows());
    let svc = v!(UserService::new(pool));
    let svc = &svc;
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(move || {
                for _ in 0..10 {
                    assert!(svc.find_user(2).is_some());
                }
            });
        }
    });
    // Concurrent first lookups may race, but the cache must absorb nearly all of them.
    assert!(stats.queries() <= 8, "too many queries: {}", stats.queries());
}
