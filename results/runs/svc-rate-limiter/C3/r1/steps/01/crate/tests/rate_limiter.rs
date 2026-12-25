use std::sync::Barrier;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use ratelimit::RateLimiter;
use ratelimit::clock::ManualClock;

fn drain(limiter: &RateLimiter, key: &str) -> u32 {
    let mut n = 0;
    while limiter.try_acquire(key) {
        n += 1;
        assert!(n <= 1_000_000, "bucket never ran dry");
    }
    n
}

#[test]
fn new_key_starts_with_full_bucket() {
    let limiter = RateLimiter::new(ManualClock::new(), 5, 1);
    assert_eq!(drain(&limiter, "k"), 5);
}

#[test]
fn empty_bucket_rejects_without_consuming() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), 1, 1);
    assert!(limiter.try_acquire("k"));
    for _ in 0..10 {
        assert!(!limiter.try_acquire("k"));
    }
    // Rejections must not have pushed the bucket into debt.
    clock.advance_millis(1_000);
    assert!(limiter.try_acquire("k"));
}

#[test]
fn keys_are_independent() {
    let limiter = RateLimiter::new(ManualClock::new(), 2, 1);
    assert_eq!(drain(&limiter, "a"), 2);
    assert_eq!(drain(&limiter, "b"), 2);
    assert!(!limiter.try_acquire("a"));
}

#[test]
fn accepts_owned_and_borrowed_keys() {
    let limiter = RateLimiter::new(ManualClock::new(), 2, 0);
    assert!(limiter.try_acquire(String::from("k")));
    assert!(limiter.try_acquire("k"));
    assert!(!limiter.try_acquire(String::from("k")));
}

#[test]
fn refills_at_configured_rate() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), 10, 4);
    drain(&limiter, "k");
    clock.advance_millis(500);
    assert_eq!(drain(&limiter, "k"), 2);
}

#[test]
fn fractional_refill_accumulates() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), 1, 1);
    drain(&limiter, "k");
    for _ in 0..3 {
        clock.advance_millis(300);
        assert!(!limiter.try_acquire("k"));
    }
    clock.advance_millis(100);
    assert!(limiter.try_acquire("k"));
    assert!(!limiter.try_acquire("k"));
}

#[test]
fn refill_never_exceeds_capacity() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), 3, 100);
    drain(&limiter, "k");
    clock.advance_millis(3_600_000);
    assert_eq!(drain(&limiter, "k"), 3);
}

#[test]
fn huge_elapsed_time_does_not_overflow() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), u32::MAX, u32::MAX);
    assert!(limiter.try_acquire("k"));
    clock.advance_millis(u64::MAX / 2);
    assert!(limiter.try_acquire("k"));
}

#[test]
fn zero_capacity_always_rejects() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), 0, 10);
    assert!(!limiter.try_acquire("k"));
    clock.advance_millis(10_000);
    assert!(!limiter.try_acquire("k"));
}

#[test]
fn zero_refill_never_recovers() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), 2, 0);
    drain(&limiter, "k");
    clock.advance_millis(1_000_000);
    assert!(!limiter.try_acquire("k"));
}

#[test]
fn clones_share_buckets() {
    let limiter = RateLimiter::new(ManualClock::new(), 2, 1);
    let other = limiter.clone();
    assert!(limiter.try_acquire("k"));
    assert!(other.try_acquire("k"));
    assert!(!limiter.try_acquire("k"));
}

#[test]
fn limiter_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<RateLimiter>();
}

#[test]
fn concurrent_callers_never_exceed_capacity() {
    const THREADS: usize = 8;
    const PER_THREAD: u32 = 500;
    const CAPACITY: u32 = 1_000;

    let limiter = RateLimiter::new(ManualClock::new(), CAPACITY, 0);
    let granted = AtomicU32::new(0);
    let barrier = Barrier::new(THREADS);
    thread::scope(|s| {
        for _ in 0..THREADS {
            s.spawn(|| {
                barrier.wait();
                for _ in 0..PER_THREAD {
                    if limiter.try_acquire("shared") {
                        granted.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    assert_eq!(granted.into_inner(), CAPACITY);
}

#[test]
fn many_distinct_keys_keep_their_state() {
    // Exercises pruning: enough keys to trigger it, and spent buckets must
    // survive while refilled ones may be forgotten without visible effect.
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), 1, 1);
    for i in 0..50_000 {
        assert!(limiter.try_acquire(format!("key-{i}")));
    }
    for i in 0..50_000 {
        assert!(
            !limiter.try_acquire(format!("key-{i}")),
            "key-{i} regained a token early"
        );
    }
    clock.advance_millis(1_000);
    for i in 50_000..100_000 {
        assert!(limiter.try_acquire(format!("key-{i}")));
    }
    for i in 0..50_000 {
        assert!(
            limiter.try_acquire(format!("key-{i}")),
            "key-{i} did not refill"
        );
    }
}

#[test]
fn debug_does_not_leak_keys() {
    let limiter = RateLimiter::new(ManualClock::new(), 3, 1);
    let secret = "552d3454-d0d5-445d-ab9f-ef2ae3a8896a";
    limiter.try_acquire(secret);
    let rendered = format!("{limiter:?}");
    assert!(rendered.contains("RateLimiter"));
    assert!(!rendered.contains(secret));
}
