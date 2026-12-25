//! A thread-safe, per-key token bucket rate limiter.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use crate::clock::Clock;

/// Tokens are tracked in thousandths so that refill can be computed exactly
/// from millisecond timestamps: a refill rate of `r` tokens per second adds
/// exactly `r` milli-tokens per elapsed millisecond.
const MILLI_TOKENS_PER_TOKEN: u64 = 1_000;

/// State of a single key's bucket.
#[derive(Debug)]
struct Bucket {
    /// Available tokens, in milli-tokens.
    milli_tokens: u64,
    /// Clock reading at which `milli_tokens` was last brought up to date.
    last_refill_millis: u64,
}

/// Limits how often each key may perform an action, using one token bucket
/// per key.
///
/// Every key starts with a full bucket of `capacity` tokens. Each bucket
/// regains `refill_per_second` tokens per second, accumulating fractional
/// tokens, and never holds more than `capacity`.
///
/// `RateLimiter` is `Send + Sync`; share a single instance across threads by
/// wrapping it in an [`std::sync::Arc`].
///
/// Buckets are created on first use and are never evicted, so memory grows
/// with the number of distinct keys seen.
///
/// # Examples
///
/// ```
/// use ratelimit::RateLimiter;
/// use ratelimit::clock::ManualClock;
///
/// let clock = ManualClock::new();
/// let limiter = RateLimiter::new(clock.clone(), 1, 1);
/// assert!(limiter.try_acquire("token-a"));
/// assert!(!limiter.try_acquire("token-a"));
/// clock.advance_millis(1_000);
/// assert!(limiter.try_acquire("token-a"));
/// ```
#[derive(Debug)]
pub struct RateLimiter<C: Clock> {
    clock: C,
    capacity_milli_tokens: u64,
    refill_milli_tokens_per_milli: u64,
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl<C: Clock> RateLimiter<C> {
    /// Creates a limiter where each key's bucket holds at most `capacity`
    /// tokens and regains `refill_per_second` tokens per second.
    ///
    /// A `capacity` of 0 rejects every request. A `refill_per_second` of 0
    /// means each key gets `capacity` requests in total and never more.
    pub fn new(clock: C, capacity: u32, refill_per_second: u32) -> Self {
        Self {
            clock,
            capacity_milli_tokens: u64::from(capacity) * MILLI_TOKENS_PER_TOKEN,
            // One token per second is one milli-token per millisecond.
            refill_milli_tokens_per_milli: u64::from(refill_per_second),
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Takes one token from `key`'s bucket and returns `true`, or returns
    /// `false` without taking anything if the bucket has less than one token.
    pub fn try_acquire(&self, key: &str) -> bool {
        // Read the clock before taking the lock to keep the critical section
        // short. Concurrent callers may therefore apply slightly out-of-order
        // timestamps; `refill` tolerates that.
        let now = self.clock.now_millis();
        // A panic while holding the lock cannot leave a bucket in an invalid
        // state (every field update is a single store), so recover from
        // poisoning instead of propagating the panic to every caller.
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);

        let bucket = match buckets.get_mut(key) {
            Some(bucket) => {
                self.refill(bucket, now);
                bucket
            }
            // Avoid allocating a `String` on the hot path for existing keys.
            None => buckets.entry(key.to_owned()).or_insert(Bucket {
                milli_tokens: self.capacity_milli_tokens,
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

    /// Adds the tokens earned since the bucket was last refilled, capped at
    /// capacity.
    fn refill(&self, bucket: &mut Bucket, now: u64) {
        // If the clock reads earlier than the last refill (the wall clock was
        // set back, or a concurrent caller read the clock later but took the
        // lock first), add nothing and keep the later timestamp so the same
        // interval is never credited twice.
        let Some(elapsed) = now.checked_sub(bucket.last_refill_millis) else {
            return;
        };
        let earned = elapsed.saturating_mul(self.refill_milli_tokens_per_milli);
        bucket.milli_tokens = bucket
            .milli_tokens
            .saturating_add(earned)
            .min(self.capacity_milli_tokens);
        bucket.last_refill_millis = now;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;

    use super::*;
    use crate::clock::ManualClock;

    /// Acquires from `key` until refused and returns how many succeeded.
    fn drain<C: Clock>(limiter: &RateLimiter<C>, key: &str) -> u32 {
        let mut acquired = 0;
        while limiter.try_acquire(key) {
            acquired += 1;
            assert!(acquired <= 1_000_000, "bucket never emptied");
        }
        acquired
    }

    #[test]
    fn new_key_starts_with_full_bucket() {
        let limiter = RateLimiter::new(ManualClock::new(), 5, 1);

        assert_eq!(drain(&limiter, "a"), 5);
    }

    #[test]
    fn empty_bucket_refuses_without_going_negative() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 1, 1);
        assert!(limiter.try_acquire("a"));

        // Repeated refusals must not borrow against future refill.
        for _ in 0..10 {
            assert!(!limiter.try_acquire("a"));
        }
        clock.advance_millis(1_000);

        assert_eq!(drain(&limiter, "a"), 1);
    }

    #[test]
    fn keys_have_independent_buckets() {
        let limiter = RateLimiter::new(ManualClock::new(), 2, 1);
        assert_eq!(drain(&limiter, "a"), 2);

        assert_eq!(drain(&limiter, "b"), 2);
        assert!(!limiter.try_acquire("a"));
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
        // One token every 333.3 ms.
        let limiter = RateLimiter::new(clock.clone(), 1, 3);
        drain(&limiter, "a");

        clock.advance_millis(200);
        assert!(!limiter.try_acquire("a"));
        clock.advance_millis(200);

        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn many_small_steps_lose_nothing() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 100, 7);
        drain(&limiter, "a");

        // Observe the bucket every millisecond for 10 seconds: 70 tokens.
        let mut acquired = 0;
        for _ in 0..10_000 {
            clock.advance_millis(1);
            if limiter.try_acquire("a") {
                acquired += 1;
            }
        }

        assert_eq!(acquired, 70);
    }

    #[test]
    fn refill_is_capped_at_capacity() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 3, 10);
        drain(&limiter, "a");

        clock.advance_millis(60_000);

        assert_eq!(drain(&limiter, "a"), 3);
    }

    #[test]
    fn idle_new_key_is_not_over_credited() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 2, 1);
        clock.advance_millis(1_000_000);

        assert_eq!(drain(&limiter, "late"), 2);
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
        drain(&limiter, "a");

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

    #[test]
    fn empty_key_is_a_valid_key() {
        let limiter = RateLimiter::new(ManualClock::new(), 1, 1);

        assert!(limiter.try_acquire(""));
        assert!(!limiter.try_acquire(""));
        assert!(limiter.try_acquire("other"));
    }

    /// A clock whose reading can be set to any value, including backwards.
    #[derive(Default)]
    struct SettableClock(AtomicU64);

    impl Clock for Arc<SettableClock> {
        fn now_millis(&self) -> u64 {
            self.0.load(Ordering::SeqCst)
        }
    }

    #[test]
    fn clock_going_backwards_does_not_double_credit() {
        let clock = Arc::new(SettableClock::default());
        clock.0.store(10_000, Ordering::SeqCst);
        let limiter = RateLimiter::new(Arc::clone(&clock), 1, 1);
        assert!(limiter.try_acquire("a"));

        // Wall clock jumps back 5 s, then advances 1 s. The bucket has not
        // legitimately earned anything since the last refill at 10 000 ms.
        clock.0.store(5_000, Ordering::SeqCst);
        assert!(!limiter.try_acquire("a"));
        clock.0.store(6_000, Ordering::SeqCst);
        assert!(!limiter.try_acquire("a"));

        clock.0.store(11_000, Ordering::SeqCst);
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<RateLimiter<ManualClock>>();
        assert_send_sync::<RateLimiter<crate::clock::SystemClock>>();
    }

    #[test]
    fn concurrent_callers_never_exceed_capacity() {
        const THREADS: usize = 16;
        const ATTEMPTS_PER_THREAD: usize = 1_000;
        const CAPACITY: u32 = 500;
        let limiter = Arc::new(RateLimiter::new(ManualClock::new(), CAPACITY, 1));

        let handles: Vec<_> = (0..THREADS)
            .map(|_| {
                let limiter = Arc::clone(&limiter);
                thread::spawn(move || {
                    (0..ATTEMPTS_PER_THREAD)
                        .filter(|_| limiter.try_acquire("shared"))
                        .count()
                })
            })
            .collect();
        let total: usize = handles.into_iter().map(|h| h.join().unwrap()).sum();

        assert_eq!(total, CAPACITY as usize);
    }

    #[test]
    fn concurrent_refill_grants_exactly_earned_tokens() {
        const THREADS: usize = 8;
        let clock = ManualClock::new();
        let limiter = Arc::new(RateLimiter::new(clock.clone(), 1_000, 1_000));
        drain(&limiter, "shared");

        // Advance time while callers race; 50 ms at 1000/s earns 50 tokens.
        let ticker = {
            let clock = clock.clone();
            thread::spawn(move || {
                for _ in 0..50 {
                    clock.advance_millis(1);
                    thread::yield_now();
                }
            })
        };
        let handles: Vec<_> = (0..THREADS)
            .map(|_| {
                let limiter = Arc::clone(&limiter);
                thread::spawn(move || {
                    (0..10_000)
                        .filter(|_| limiter.try_acquire("shared"))
                        .count()
                })
            })
            .collect();
        ticker.join().unwrap();
        let mut total: usize = handles.into_iter().map(|h| h.join().unwrap()).sum();
        // Collect anything earned after the racing callers finished.
        total += drain(&limiter, "shared") as usize;

        assert_eq!(total, 50);
    }
}
