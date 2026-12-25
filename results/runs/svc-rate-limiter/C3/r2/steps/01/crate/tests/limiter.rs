use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::thread;

use ratelimit::RateLimiter;
use ratelimit::clock::{Clock, ManualClock, SystemClock};

fn drain(limiter: &RateLimiter<ManualClock>, key: &str) -> usize {
    // Bounded so a limiter bug fails the test instead of hanging it.
    (0..10_000).take_while(|_| limiter.try_acquire(key)).count()
}

#[test]
fn new_key_starts_full_then_rejects() {
    let limiter = RateLimiter::new(ManualClock::new(), 3, 1);
    assert_eq!(drain(&limiter, "a"), 3);
    assert!(!limiter.try_acquire("a"));
}

#[test]
fn keys_are_independent() {
    let limiter = RateLimiter::new(ManualClock::new(), 2, 1);
    assert_eq!(drain(&limiter, "a"), 2);
    assert_eq!(drain(&limiter, "b"), 2);
}

#[test]
fn rejection_takes_nothing() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), 1, 1);
    assert!(limiter.try_acquire("a"));
    for _ in 0..10 {
        assert!(!limiter.try_acquire("a"));
    }
    clock.advance_millis(1_000);
    assert!(limiter.try_acquire("a"));
}

#[test]
fn refills_over_time() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), 10, 2);
    drain(&limiter, "a");
    clock.advance_millis(1_500);
    assert_eq!(drain(&limiter, "a"), 3);
}

#[test]
fn fractional_refill_accumulates_across_calls() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), 5, 3);
    drain(&limiter, "a");
    // 3 tokens/s => one token per 333.33 ms. Poll often; partial tokens must not be lost.
    let mut granted = 0;
    for _ in 0..100 {
        clock.advance_millis(10);
        granted += usize::from(limiter.try_acquire("a"));
    }
    assert_eq!(granted, 3);
}

#[test]
fn refill_never_exceeds_capacity() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), 4, 100);
    drain(&limiter, "a");
    clock.advance_millis(3_600_000);
    assert_eq!(drain(&limiter, "a"), 4);
}

#[test]
fn zero_capacity_always_rejects() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), 0, 10);
    assert!(!limiter.try_acquire("a"));
    clock.advance_millis(10_000);
    assert!(!limiter.try_acquire("a"));
}

#[test]
fn zero_refill_never_recovers() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), 2, 0);
    assert_eq!(drain(&limiter, "a"), 2);
    clock.advance_millis(u64::MAX / 2);
    assert!(!limiter.try_acquire("a"));
}

#[test]
fn huge_elapsed_time_does_not_overflow() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), u32::MAX, u32::MAX);
    assert!(limiter.try_acquire("a"));
    clock.advance_millis(u64::MAX);
    assert!(limiter.try_acquire("a"));
}

#[test]
fn clones_share_buckets() {
    let limiter = RateLimiter::new(ManualClock::new(), 2, 1);
    let other = limiter.clone();
    assert!(limiter.try_acquire("a"));
    assert!(other.try_acquire("a"));
    assert!(!limiter.try_acquire("a"));
}

#[test]
fn concurrent_callers_never_exceed_capacity() {
    let limiter = RateLimiter::new(ManualClock::new(), 100, 1);
    let granted = AtomicUsize::new(0);
    thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                for _ in 0..50 {
                    if limiter.try_acquire("shared") {
                        granted.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    assert_eq!(granted.into_inner(), 100);
}

#[test]
fn prune_drops_only_full_buckets() {
    let clock = ManualClock::new();
    let limiter = RateLimiter::new(clock.clone(), 2, 1);
    limiter.try_acquire("a");
    drain(&limiter, "b");
    assert_eq!(limiter.len(), 2);

    clock.advance_millis(1_000); // "a" is full again, "b" has 1 of 2
    assert_eq!(limiter.prune(), 1);
    assert_eq!(limiter.len(), 1);

    // Pruning must not change decisions: "b" still has exactly one token.
    assert_eq!(drain(&limiter, "b"), 1);
    assert_eq!(drain(&limiter, "a"), 2);
}

/// A clock whose readings can go backwards, like wall-clock time.
#[derive(Debug, Clone, Default)]
struct SettableClock(Arc<AtomicU64>);

impl SettableClock {
    fn set(&self, millis: u64) {
        self.0.store(millis, Ordering::SeqCst);
    }
}

impl Clock for SettableClock {
    fn now_millis(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

#[test]
fn clock_going_backwards_does_not_grant_extra_tokens() {
    let clock = SettableClock::default();
    clock.set(10_000);
    let limiter = RateLimiter::new(clock.clone(), 1, 1);
    assert!(limiter.try_acquire("a"));

    clock.set(5_000); // jump back 5 s
    assert!(!limiter.try_acquire("a"));
    clock.set(9_000); // still before the last observed time
    assert!(!limiter.try_acquire("a"));
    clock.set(11_000); // 1 s past the last observed time
    assert!(limiter.try_acquire("a"));
}

#[test]
fn debug_does_not_reveal_keys() {
    let limiter = RateLimiter::new(ManualClock::new(), 1, 1);
    limiter.try_acquire("secret-api-token");
    let rendered = format!("{limiter:?}");
    assert!(rendered.contains("RateLimiter"));
    assert!(!rendered.contains("secret-api-token"));
}

#[test]
fn works_with_system_clock() {
    let limiter = RateLimiter::new(SystemClock, 1, 0);
    assert!(limiter.try_acquire("a"));
    assert!(!limiter.try_acquire("a"));
}

#[test]
fn limiter_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<RateLimiter<SystemClock>>();
    assert_send_sync::<RateLimiter<ManualClock>>();
}
