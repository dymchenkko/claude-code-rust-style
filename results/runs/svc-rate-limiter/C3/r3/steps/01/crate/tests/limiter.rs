use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use ratelimit::RateLimiter;
use ratelimit::clock::{Clock, ManualClock, SystemClock};

fn limiter(capacity: u32, refill: u32) -> (RateLimiter<ManualClock>, ManualClock) {
    let clock = ManualClock::new();
    (RateLimiter::new(clock.clone(), capacity, refill), clock)
}

fn drain(limiter: &RateLimiter<ManualClock>, key: &str) -> usize {
    std::iter::from_fn(|| limiter.try_acquire(key).then_some(())).count()
}

#[test]
fn new_key_starts_with_full_bucket() {
    let (limiter, _) = limiter(5, 1);
    assert_eq!(drain(&limiter, "a"), 5);
    assert!(!limiter.try_acquire("a"));
}

#[test]
fn keys_have_independent_buckets() {
    let (limiter, _) = limiter(2, 1);
    assert_eq!(drain(&limiter, "a"), 2);
    assert!(limiter.try_acquire("b"));
    assert!(limiter.try_acquire(String::from("b")));
    assert!(!limiter.try_acquire("b"));
}

#[test]
fn refills_at_configured_rate() {
    let (limiter, clock) = limiter(10, 2);
    drain(&limiter, "a");

    clock.advance_millis(1_000);
    assert_eq!(drain(&limiter, "a"), 2);

    clock.advance_millis(2_500);
    assert_eq!(drain(&limiter, "a"), 5);
}

#[test]
fn fractional_refill_accumulates() {
    // One token every 1000 ms, observed in 300 ms steps.
    let (limiter, clock) = limiter(1, 1);
    assert!(limiter.try_acquire("a"));

    for _ in 0..3 {
        clock.advance_millis(300);
        assert!(!limiter.try_acquire("a"));
    }
    clock.advance_millis(100);
    assert!(limiter.try_acquire("a"));
}

#[test]
fn failed_acquire_takes_nothing() {
    let (limiter, clock) = limiter(1, 1);
    assert!(limiter.try_acquire("a"));
    clock.advance_millis(500);
    for _ in 0..10 {
        assert!(!limiter.try_acquire("a"));
    }
    clock.advance_millis(500);
    assert!(limiter.try_acquire("a"));
}

#[test]
fn refill_never_exceeds_capacity() {
    let (limiter, clock) = limiter(3, 100);
    assert!(limiter.try_acquire("a"));
    clock.advance_millis(60 * 60 * 1_000);
    assert_eq!(drain(&limiter, "a"), 3);
}

#[test]
fn huge_elapsed_time_does_not_overflow() {
    let (limiter, clock) = limiter(u32::MAX, u32::MAX);
    assert!(limiter.try_acquire("a"));
    clock.advance_millis(u64::MAX / 2);
    assert!(limiter.try_acquire("a"));
}

#[test]
fn zero_capacity_rejects_everything() {
    let (limiter, clock) = limiter(0, 10);
    assert!(!limiter.try_acquire("a"));
    clock.advance_millis(10_000);
    assert!(!limiter.try_acquire("a"));
}

#[test]
fn zero_refill_never_replenishes() {
    let (limiter, clock) = limiter(2, 0);
    assert_eq!(drain(&limiter, "a"), 2);
    clock.advance_millis(1_000_000);
    assert!(!limiter.try_acquire("a"));
}

#[test]
fn clones_share_buckets() {
    let (limiter, _) = limiter(2, 1);
    let other = limiter.clone();
    assert!(limiter.try_acquire("a"));
    assert!(other.try_acquire("a"));
    assert!(!limiter.try_acquire("a"));
}

#[test]
fn concurrent_callers_never_exceed_capacity() {
    const THREADS: usize = 16;
    const ATTEMPTS: usize = 1_000;
    let (limiter, _) = limiter(500, 1);
    let granted = Arc::new(AtomicUsize::new(0));

    thread::scope(|s| {
        for _ in 0..THREADS {
            s.spawn(|| {
                for _ in 0..ATTEMPTS {
                    if limiter.try_acquire("shared") {
                        granted.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });

    assert_eq!(granted.load(Ordering::Relaxed), 500);
}

#[test]
fn clock_going_backwards_does_not_grant_tokens() {
    struct Backwards(AtomicUsize);
    impl Clock for Backwards {
        fn now_millis(&self) -> u64 {
            // 10_000, then 0, 0, ...
            if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
                10_000
            } else {
                0
            }
        }
    }

    let limiter = RateLimiter::new(Backwards(AtomicUsize::new(0)), 1, 1);
    assert!(limiter.try_acquire("a"));
    assert!(!limiter.try_acquire("a"));
    assert!(!limiter.try_acquire("a"));
}

#[test]
fn prune_drops_only_full_buckets() {
    let (limiter, clock) = limiter(2, 1);
    assert!(limiter.try_acquire("a"));
    drain(&limiter, "b");
    assert_eq!(limiter.len(), 2);

    clock.advance_millis(1_000);
    limiter.prune();
    // "a" is full again; "b" holds 1 of 2 tokens and must be kept.
    assert_eq!(limiter.len(), 1);
    assert_eq!(drain(&limiter, "b"), 1);

    clock.advance_millis(2_000);
    limiter.prune();
    assert!(limiter.is_empty());
    assert_eq!(drain(&limiter, "a"), 2);
}

#[test]
fn works_with_system_clock_across_threads() {
    fn assert_send_sync<T: Send + Sync + 'static>(_: &T) {}
    let limiter = RateLimiter::new(SystemClock, 1, 0);
    assert_send_sync(&limiter);

    let worker = limiter.clone();
    assert!(
        thread::spawn(move || worker.try_acquire("job"))
            .join()
            .unwrap()
    );
    assert!(!limiter.try_acquire("job"));
}

#[test]
fn debug_does_not_reveal_keys() {
    let (limiter, _) = limiter(2, 1);
    limiter.try_acquire("secret-api-token");
    let rendered = format!("{limiter:?}");
    assert!(rendered.contains("RateLimiter"));
    assert!(!rendered.contains("secret-api-token"));
}
