#[macro_use]
mod support;

use std::sync::atomic::{AtomicUsize, Ordering};

use ratelimit::RateLimiter;
use ratelimit::clock::ManualClock;

#[test]
fn bucket_empties_and_refills() {
    let clock = ManualClock::new();
    let limiter = v!(RateLimiter::new(clock.clone(), 3, 1));
    assert!(limiter.try_acquire("a"));
    assert!(limiter.try_acquire("a"));
    assert!(limiter.try_acquire("a"));
    assert!(!limiter.try_acquire("a"));
    clock.advance_millis(1_000);
    assert!(limiter.try_acquire("a"));
    assert!(!limiter.try_acquire("a"));
}

#[test]
fn fractional_refill_accumulates_and_caps() {
    let clock = ManualClock::new();
    let limiter = v!(RateLimiter::new(clock.clone(), 2, 2));
    assert!(limiter.try_acquire("k"));
    assert!(limiter.try_acquire("k"));
    assert!(!limiter.try_acquire("k"));
    clock.advance_millis(250);
    assert!(!limiter.try_acquire("k"));
    clock.advance_millis(250);
    assert!(limiter.try_acquire("k"));
    clock.advance_millis(60_000);
    assert!(limiter.try_acquire("k"));
    assert!(limiter.try_acquire("k"));
    assert!(!limiter.try_acquire("k"), "bucket must not exceed capacity");
}

#[test]
fn keys_are_independent() {
    let clock = ManualClock::new();
    let limiter = v!(RateLimiter::new(clock, 1, 1));
    let owned = String::from("b");
    assert!(limiter.try_acquire("a"));
    assert!(!limiter.try_acquire("a"));
    assert!(limiter.try_acquire(&owned));
}

#[test]
fn shared_across_threads_never_over_grants() {
    let clock = ManualClock::new();
    let limiter = v!(RateLimiter::new(clock, 50, 1));
    let granted = AtomicUsize::new(0);
    let (limiter, granted) = (&limiter, &granted);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(move || {
                for _ in 0..20 {
                    if limiter.try_acquire("shared") {
                        granted.fetch_add(1, Ordering::SeqCst);
                    }
                }
            });
        }
    });
    assert_eq!(granted.load(Ordering::SeqCst), 50);
}
