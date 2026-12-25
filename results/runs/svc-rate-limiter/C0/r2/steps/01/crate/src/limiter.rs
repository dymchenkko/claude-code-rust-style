//! Token-bucket rate limiter keyed by string.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use crate::clock::Clock;

/// Token amounts are tracked in thousandths of a token. With time measured in
/// milliseconds, a refill of `r` tokens/second is exactly `r` milli-tokens per
/// millisecond, so fractional refill accumulates with no rounding drift.
const MILLI: u64 = 1000;

#[derive(Debug)]
struct Bucket {
    /// Available tokens, in milli-tokens.
    tokens: u64,
    /// Clock reading up to which refill has been credited.
    last_millis: u64,
}

/// Limits how often each key may perform an action, using one token bucket per key.
///
/// Every key starts with a full bucket of `capacity` tokens. Each bucket regains
/// `refill_per_second` tokens per second (fractional refill accumulates), never
/// exceeding `capacity`.
///
/// `RateLimiter` is `Send + Sync`; create it once and share it (e.g. in an
/// `Arc`) across threads. All methods take `&self`.
#[derive(Debug)]
pub struct RateLimiter<C> {
    clock: C,
    /// Capacity in milli-tokens.
    capacity: u64,
    /// Refill rate in milli-tokens per millisecond (== tokens per second).
    refill_per_milli: u64,
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl<C: Clock> RateLimiter<C> {
    /// Creates a limiter where each key holds up to `capacity` tokens and regains
    /// `refill_per_second` tokens per second.
    pub fn new(clock: C, capacity: u32, refill_per_second: u32) -> Self {
        Self {
            clock,
            capacity: u64::from(capacity) * MILLI,
            refill_per_milli: u64::from(refill_per_second),
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Takes one token from `key`'s bucket and returns `true`, or returns `false`
    /// and takes nothing if fewer than one whole token is available.
    pub fn try_acquire(&self, key: &str) -> bool {
        let mut buckets = self.lock();
        // Read the clock while holding the lock so that, per bucket, observed
        // times are non-decreasing in lock order.
        let now = self.clock.now_millis();

        let bucket = match buckets.get_mut(key) {
            Some(bucket) => {
                self.refill(bucket, now);
                bucket
            }
            None => buckets.entry(key.to_owned()).or_insert(Bucket {
                tokens: self.capacity,
                last_millis: now,
            }),
        };

        if bucket.tokens >= MILLI {
            bucket.tokens -= MILLI;
            true
        } else {
            false
        }
    }

    fn refill(&self, bucket: &mut Bucket, now: u64) {
        // A wall clock can step backwards. In that case credit nothing and keep
        // `last_millis` where it is, so the same interval is never credited twice.
        let Some(elapsed) = now.checked_sub(bucket.last_millis) else {
            return;
        };
        let added = elapsed.saturating_mul(self.refill_per_milli);
        bucket.tokens = bucket.tokens.saturating_add(added).min(self.capacity);
        bucket.last_millis = now;
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Bucket>> {
        // Every mutation leaves the map consistent, so a panic elsewhere while
        // holding the lock doesn't invalidate the data; recover from poisoning.
        self.buckets.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{ManualClock, SystemClock};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use std::thread;

    fn drain(limiter: &RateLimiter<impl Clock>, key: &str) -> usize {
        let mut n = 0;
        while limiter.try_acquire(key) {
            n += 1;
            assert!(n <= 1_000_000, "bucket never emptied");
        }
        n
    }

    #[test]
    fn starts_full_and_empties() {
        let limiter = RateLimiter::new(ManualClock::new(), 3, 1);
        assert!(limiter.try_acquire("a"));
        assert!(limiter.try_acquire("a"));
        assert!(limiter.try_acquire("a"));
        assert!(!limiter.try_acquire("a"));
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn keys_are_independent() {
        let limiter = RateLimiter::new(ManualClock::new(), 2, 1);
        assert_eq!(drain(&limiter, "a"), 2);
        assert_eq!(drain(&limiter, "b"), 2);
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn refills_over_time() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 5, 2);
        assert_eq!(drain(&limiter, "a"), 5);

        clock.advance_millis(1000);
        assert_eq!(drain(&limiter, "a"), 2);

        clock.advance_millis(499);
        assert!(!limiter.try_acquire("a"));
        clock.advance_millis(1);
        assert!(limiter.try_acquire("a"));
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn fractional_refill_accumulates() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 1, 3);
        assert!(limiter.try_acquire("a"));
        // 1/3 token per 333.33ms; check frequently so no single step yields a token.
        for _ in 0..33 {
            clock.advance_millis(10);
            assert!(!limiter.try_acquire("a"));
        }
        clock.advance_millis(4); // 334ms * 3/1000 = 1.002 tokens
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn failed_acquire_takes_nothing() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 1, 1);
        assert!(limiter.try_acquire("a"));
        clock.advance_millis(500);
        // Failed attempts must not consume the half token accrued so far.
        for _ in 0..10 {
            assert!(!limiter.try_acquire("a"));
        }
        clock.advance_millis(500);
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn refill_capped_at_capacity() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 3, 10);
        assert!(limiter.try_acquire("a"));
        clock.advance_millis(3_600_000);
        assert_eq!(drain(&limiter, "a"), 3);
    }

    #[test]
    fn huge_elapsed_does_not_overflow() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), u32::MAX, u32::MAX);
        assert!(limiter.try_acquire("a"));
        clock.advance_millis(u64::MAX / 2);
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn zero_capacity_always_denies() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 0, 100);
        assert!(!limiter.try_acquire("a"));
        clock.advance_millis(10_000);
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn zero_refill_never_refills() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 2, 0);
        assert_eq!(drain(&limiter, "a"), 2);
        clock.advance_millis(1_000_000);
        assert!(!limiter.try_acquire("a"));
    }

    /// A clock that can be set to arbitrary values, including backwards.
    #[derive(Clone, Default)]
    struct SettableClock(Arc<AtomicU64>);
    impl Clock for SettableClock {
        fn now_millis(&self) -> u64 {
            self.0.load(Ordering::SeqCst)
        }
    }

    #[test]
    fn clock_going_backwards_grants_nothing_extra() {
        let clock = SettableClock::default();
        clock.0.store(10_000, Ordering::SeqCst);
        let limiter = RateLimiter::new(clock.clone(), 1, 1);
        assert!(limiter.try_acquire("a"));

        clock.0.store(5_000, Ordering::SeqCst); // step back 5s
        assert!(!limiter.try_acquire("a"));
        clock.0.store(10_500, Ordering::SeqCst); // only 0.5s past the last credited point
        assert!(!limiter.try_acquire("a"));
        clock.0.store(11_000, Ordering::SeqCst);
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn works_with_system_clock() {
        let limiter = RateLimiter::new(SystemClock, 2, 0);
        assert!(limiter.try_acquire("tok"));
        assert!(limiter.try_acquire("tok"));
        assert!(!limiter.try_acquire("tok"));
    }

    #[test]
    fn is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<RateLimiter<ManualClock>>();
        assert_send_sync::<RateLimiter<SystemClock>>();
        assert_send_sync::<RateLimiter<Box<dyn Clock>>>();
    }

    #[test]
    fn concurrent_acquires_never_exceed_capacity() {
        const CAPACITY: u32 = 1000;
        const THREADS: usize = 16;
        let limiter = Arc::new(RateLimiter::new(ManualClock::new(), CAPACITY, 0));
        let granted = Arc::new(AtomicUsize::new(0));

        let handles: Vec<_> = (0..THREADS)
            .map(|_| {
                let limiter = Arc::clone(&limiter);
                let granted = Arc::clone(&granted);
                thread::spawn(move || {
                    for _ in 0..200 {
                        if limiter.try_acquire("shared") {
                            granted.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        // 16 * 200 = 3200 attempts against 1000 tokens.
        assert_eq!(granted.load(Ordering::Relaxed), CAPACITY as usize);
    }

    #[test]
    fn concurrent_with_advancing_clock_matches_budget() {
        // Middleware threads hammer a key while another thread (like a scheduler)
        // advances time. Total grants must equal capacity + refilled tokens.
        let clock = ManualClock::new();
        let limiter = Arc::new(RateLimiter::new(clock.clone(), 10, 1000)); // 1 token/ms
        let granted = Arc::new(AtomicUsize::new(0));

        let workers: Vec<_> = (0..8)
            .map(|_| {
                let limiter = Arc::clone(&limiter);
                let granted = Arc::clone(&granted);
                thread::spawn(move || {
                    for _ in 0..5000 {
                        if limiter.try_acquire("k") {
                            granted.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                })
            })
            .collect();
        let ticker = {
            let clock = clock.clone();
            thread::spawn(move || {
                for _ in 0..100 {
                    clock.advance_millis(1);
                    thread::yield_now();
                }
            })
        };
        for h in workers {
            h.join().unwrap();
        }
        ticker.join().unwrap();

        // Collect any refill the workers didn't consume, then check the books balance.
        let leftover = drain(&limiter, "k");
        let total = granted.load(Ordering::Relaxed) + leftover;
        // Bucket was full at t=0 (10 tokens) and gained 1 token/ms for 100ms, but
        // refill while full is discarded, so total is at most 10 + 100.
        assert!(total <= 110, "granted {total} > 110");
        assert!(total >= 10);
    }
}
