//! A token-bucket rate limiter keyed by client identifier.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use crate::clock::Clock;

/// Number of internal sub-token units per whole token.
///
/// The clock has millisecond resolution, so tracking tokens in thousandths
/// makes refill exact: `elapsed_ms * refill_per_second` milli-tokens are
/// gained over `elapsed_ms` milliseconds, with no rounding loss.
const MILLI_TOKENS_PER_TOKEN: u64 = 1_000;

/// The state of one key's bucket.
#[derive(Debug)]
struct Bucket {
    /// Available tokens, in milli-tokens.
    milli_tokens: u64,
    /// Clock reading at the last refill.
    last_refill_millis: u64,
}

/// Limits how often each key may perform an action, using one token bucket
/// per key.
///
/// Every key starts with a full bucket of `capacity` tokens. Each bucket
/// regains `refill_per_second` tokens per second (fractional amounts
/// accumulate) and never holds more than `capacity`.
///
/// `RateLimiter` is `Send + Sync`; share one instance across threads by
/// wrapping it in an [`std::sync::Arc`].
///
/// Buckets are created on first use and are never removed, so memory grows
/// with the number of distinct keys seen.
#[derive(Debug)]
pub struct RateLimiter<C: Clock> {
    clock: C,
    capacity_milli: u64,
    refill_per_second: u64,
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl<C: Clock> RateLimiter<C> {
    /// Creates a limiter whose buckets hold up to `capacity` tokens and
    /// regain `refill_per_second` tokens per second.
    ///
    /// A `capacity` of zero rejects every request. A `refill_per_second` of
    /// zero means each key may act at most `capacity` times in total.
    pub fn new(clock: C, capacity: u32, refill_per_second: u32) -> Self {
        Self {
            clock,
            capacity_milli: u64::from(capacity) * MILLI_TOKENS_PER_TOKEN,
            refill_per_second: u64::from(refill_per_second),
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Takes one token from `key`'s bucket.
    ///
    /// Returns `true` if a token was taken, or `false` (taking nothing) if
    /// the bucket holds less than one whole token.
    pub fn try_acquire(&self, key: &str) -> bool {
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        // Read the clock while holding the lock so that readings applied to a
        // bucket are taken in the same order the bucket is updated.
        let now = self.clock.now_millis();

        let bucket = match buckets.get_mut(key) {
            Some(bucket) => {
                self.refill(bucket, now);
                bucket
            }
            None => buckets.entry(key.to_owned()).or_insert(Bucket {
                milli_tokens: self.capacity_milli,
                last_refill_millis: now,
            }),
        };

        if bucket.milli_tokens >= MILLI_TOKENS_PER_TOKEN {
            bucket.milli_tokens -= MILLI_TOKENS_PER_TOKEN;
            true
        } else {
            false
        }
    }

    /// Adds the tokens earned since the bucket's last refill.
    fn refill(&self, bucket: &mut Bucket, now: u64) {
        // A wall clock can step backwards (e.g. an NTP correction). Treat that
        // as no time having passed and measure future refills from `now`.
        let elapsed_millis = now.saturating_sub(bucket.last_refill_millis);
        // Milliseconds times tokens-per-second gives milli-tokens directly.
        let earned = elapsed_millis.saturating_mul(self.refill_per_second);
        bucket.milli_tokens = bucket
            .milli_tokens
            .saturating_add(earned)
            .min(self.capacity_milli);
        bucket.last_refill_millis = now;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use std::thread;

    use super::*;
    use crate::clock::{ManualClock, SystemClock};

    /// Acquires from `key` until refused and returns how many succeeded.
    fn drain(limiter: &RateLimiter<impl Clock>, key: &str) -> u32 {
        let mut count = 0;
        while limiter.try_acquire(key) {
            count += 1;
            assert!(count <= 1_000_000, "bucket never emptied");
        }
        count
    }

    #[test]
    fn new_key_starts_with_full_bucket() {
        let limiter = RateLimiter::new(ManualClock::new(), 5, 1);
        assert_eq!(drain(&limiter, "a"), 5);
    }

    #[test]
    fn empty_bucket_refuses_without_going_negative() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 2, 1);
        assert_eq!(drain(&limiter, "a"), 2);
        for _ in 0..10 {
            assert!(!limiter.try_acquire("a"));
        }
        // Refused calls took nothing: one second later exactly one is back.
        clock.advance_millis(1_000);
        assert_eq!(drain(&limiter, "a"), 1);
    }

    #[test]
    fn keys_are_independent() {
        let limiter = RateLimiter::new(ManualClock::new(), 1, 1);
        assert!(limiter.try_acquire("a"));
        assert!(!limiter.try_acquire("a"));
        assert!(limiter.try_acquire("b"));
    }

    #[test]
    fn refills_at_configured_rate() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 10, 3);
        drain(&limiter, "a");
        clock.advance_millis(2_000);
        assert_eq!(drain(&limiter, "a"), 6);
    }

    #[test]
    fn fractional_refill_accumulates() {
        let clock = ManualClock::new();
        // One token every 500 ms.
        let limiter = RateLimiter::new(clock.clone(), 1, 2);
        drain(&limiter, "a");
        for _ in 0..4 {
            clock.advance_millis(100);
            assert!(!limiter.try_acquire("a"));
        }
        clock.advance_millis(100);
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn many_tiny_steps_lose_nothing() {
        let clock = ManualClock::new();
        // 1 token/s checked every millisecond for 3 s yields exactly 3.
        let limiter = RateLimiter::new(clock.clone(), 100, 1);
        drain(&limiter, "a");
        let mut acquired = 0;
        for _ in 0..3_000 {
            clock.advance_millis(1);
            if limiter.try_acquire("a") {
                acquired += 1;
            }
        }
        assert_eq!(acquired, 3);
    }

    #[test]
    fn refill_never_exceeds_capacity() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 3, 10);
        drain(&limiter, "a");
        clock.advance_millis(60_000);
        assert_eq!(drain(&limiter, "a"), 3);
    }

    #[test]
    fn idle_full_bucket_does_not_bank_time() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 2, 1);
        assert!(limiter.try_acquire("a"));
        clock.advance_millis(10_000);
        // Refilled to capacity (2), not 1 + 10.
        assert_eq!(drain(&limiter, "a"), 2);
        clock.advance_millis(999);
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn zero_capacity_always_refuses() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 0, 100);
        assert!(!limiter.try_acquire("a"));
        clock.advance_millis(10_000);
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn zero_refill_never_replenishes() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 2, 0);
        assert_eq!(drain(&limiter, "a"), 2);
        clock.advance_millis(1_000_000);
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn extreme_values_do_not_overflow() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), u32::MAX, u32::MAX);
        assert!(limiter.try_acquire("a"));
        clock.advance_millis(u64::MAX / 2);
        assert!(limiter.try_acquire("a"));
    }

    /// A clock that can be set to any reading, including an earlier one.
    /// Clones share the same reading.
    #[derive(Clone, Default)]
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
    fn clock_going_backwards_grants_nothing_and_resumes() {
        let clock = SettableClock::default();
        clock.set(10_000);
        let limiter = RateLimiter::new(clock.clone(), 1, 1);
        assert!(limiter.try_acquire("a"));
        clock.set(5_000);
        assert!(!limiter.try_acquire("a"));
        // Refill is measured from the new, earlier reading.
        clock.set(5_999);
        assert!(!limiter.try_acquire("a"));
        clock.set(6_000);
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn concurrent_acquires_never_exceed_capacity() {
        const THREADS: usize = 16;
        const ATTEMPTS_PER_THREAD: usize = 1_000;
        const CAPACITY: u32 = 500;

        let limiter = Arc::new(RateLimiter::new(ManualClock::new(), CAPACITY, 1));
        let granted = Arc::new(AtomicUsize::new(0));
        let handles: Vec<_> = (0..THREADS)
            .map(|_| {
                let limiter = Arc::clone(&limiter);
                let granted = Arc::clone(&granted);
                thread::spawn(move || {
                    for _ in 0..ATTEMPTS_PER_THREAD {
                        if limiter.try_acquire("shared") {
                            granted.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(granted.load(Ordering::Relaxed), CAPACITY as usize);
    }

    #[test]
    fn concurrent_acquires_with_advancing_clock() {
        const THREADS: usize = 8;
        const STEPS: u64 = 200;

        let clock = ManualClock::new();
        let limiter = Arc::new(RateLimiter::new(clock.clone(), 10, 5));
        let granted = Arc::new(AtomicUsize::new(0));
        let workers: Vec<_> = (0..THREADS)
            .map(|_| {
                let limiter = Arc::clone(&limiter);
                let granted = Arc::clone(&granted);
                thread::spawn(move || {
                    for _ in 0..5_000 {
                        if limiter.try_acquire("k") {
                            granted.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                })
            })
            .collect();
        for _ in 0..STEPS {
            clock.advance_millis(10);
            thread::yield_now();
        }
        for worker in workers {
            worker.join().unwrap();
        }
        // Upper bound: initial capacity plus everything that could refill.
        let max = 10 + (STEPS * 10 * 5 / 1_000) as usize;
        assert!(granted.load(Ordering::Relaxed) <= max);
    }

    #[test]
    fn works_with_system_clock() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<RateLimiter<SystemClock>>();

        let limiter = RateLimiter::new(SystemClock, 2, 1);
        assert!(limiter.try_acquire("a"));
        assert!(limiter.try_acquire("a"));
        assert!(!limiter.try_acquire("a"));
    }
}
