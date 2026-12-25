//! A thread-safe token-bucket rate limiter keyed by client identifier.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use crate::clock::Clock;

/// Token amounts are stored in thousandths of a token.
///
/// With a millisecond clock this makes refill exact integer arithmetic:
/// `refill_per_second` tokens per second equals `refill_per_second`
/// millitokens per millisecond, so fractional refill accumulates without
/// floating-point drift.
const MILLITOKENS_PER_TOKEN: u64 = 1_000;

/// The state of one key's bucket.
#[derive(Debug)]
struct Bucket {
    /// Available tokens, in millitokens.
    millitokens: u64,
    /// Clock reading at which `millitokens` was last brought up to date.
    last_refill_millis: u64,
}

/// Limits how often each key may perform an action, using one token bucket
/// per key.
///
/// Every key starts with a full bucket of `capacity` tokens. Each bucket
/// regains `refill_per_second` tokens per second, accumulating fractional
/// tokens, and never holds more than `capacity`.
///
/// `RateLimiter` is `Send + Sync`; create it once and share it between
/// threads, for example via `Arc<RateLimiter<_>>`.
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
pub struct RateLimiter<C> {
    clock: C,
    capacity_millitokens: u64,
    /// Millitokens regained per elapsed millisecond.
    refill_millitokens_per_milli: u64,
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl<C: Clock> RateLimiter<C> {
    /// Creates a limiter where each key may hold up to `capacity` tokens and
    /// regains `refill_per_second` tokens per second.
    ///
    /// A `capacity` of 0 rejects every request. A `refill_per_second` of 0
    /// means each key gets `capacity` acquisitions in total.
    pub fn new(clock: C, capacity: u32, refill_per_second: u32) -> Self {
        Self {
            clock,
            capacity_millitokens: u64::from(capacity) * MILLITOKENS_PER_TOKEN,
            // tokens/s * 1000 millitokens/token / 1000 ms/s.
            refill_millitokens_per_milli: u64::from(refill_per_second),
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Takes one token from `key`'s bucket.
    ///
    /// Returns `true` if a token was taken, or `false` (taking nothing) if
    /// the bucket holds less than one whole token.
    pub fn try_acquire(&self, key: &str) -> bool {
        let mut buckets = self.lock_buckets();
        // Read the clock while holding the lock so that clock readings are
        // applied to each bucket in non-decreasing order.
        let now = self.clock.now_millis();

        let bucket = match buckets.get_mut(key) {
            Some(bucket) => bucket,
            None => buckets.entry(key.to_owned()).or_insert(Bucket {
                millitokens: self.capacity_millitokens,
                last_refill_millis: now,
            }),
        };

        self.refill(bucket, now);

        if bucket.millitokens >= MILLITOKENS_PER_TOKEN {
            bucket.millitokens -= MILLITOKENS_PER_TOKEN;
            true
        } else {
            false
        }
    }

    /// Credits `bucket` with the tokens earned since its last refill.
    fn refill(&self, bucket: &mut Bucket, now: u64) {
        // A wall clock may step backwards (e.g. NTP adjustment). Treat that as
        // no time passing and keep the later timestamp, so the same interval
        // is never credited twice.
        if now <= bucket.last_refill_millis {
            return;
        }
        let elapsed = now - bucket.last_refill_millis;
        let earned = elapsed.saturating_mul(self.refill_millitokens_per_milli);
        bucket.millitokens = bucket
            .millitokens
            .saturating_add(earned)
            .min(self.capacity_millitokens);
        bucket.last_refill_millis = now;
    }

    /// Locks the bucket map.
    ///
    /// Bucket updates cannot panic part-way through, so the map is always
    /// consistent and a poisoned lock can be safely recovered.
    fn lock_buckets(&self) -> MutexGuard<'_, HashMap<String, Bucket>> {
        self.buckets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use std::thread;

    use super::*;
    use crate::clock::ManualClock;

    /// A clock whose time can be set to any value, including backwards.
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

    fn acquire_n(limiter: &RateLimiter<impl Clock>, key: &str, n: usize) -> usize {
        (0..n).filter(|_| limiter.try_acquire(key)).count()
    }

    #[test]
    fn new_key_starts_with_full_bucket() {
        let limiter = RateLimiter::new(ManualClock::new(), 5, 1);
        assert_eq!(acquire_n(&limiter, "a", 5), 5);
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn keys_have_independent_buckets() {
        let limiter = RateLimiter::new(ManualClock::new(), 2, 1);
        assert_eq!(acquire_n(&limiter, "a", 3), 2);
        assert_eq!(acquire_n(&limiter, "b", 3), 2);
    }

    #[test]
    fn bucket_created_later_starts_full() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 3, 1);
        clock.advance_millis(10_000);
        assert_eq!(acquire_n(&limiter, "late", 4), 3);
    }

    #[test]
    fn failed_acquire_takes_nothing() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 1, 1);
        assert!(limiter.try_acquire("a"));
        for _ in 0..10 {
            assert!(!limiter.try_acquire("a"));
        }
        clock.advance_millis(1_000);
        assert!(limiter.try_acquire("a"));
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn refills_at_configured_rate() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 10, 2);
        assert_eq!(acquire_n(&limiter, "a", 10), 10);
        clock.advance_millis(1_000);
        assert_eq!(acquire_n(&limiter, "a", 10), 2);
    }

    #[test]
    fn fractional_refill_accumulates() {
        let clock = ManualClock::new();
        // One token every 333.33 ms.
        let limiter = RateLimiter::new(clock.clone(), 1, 3);
        assert!(limiter.try_acquire("a"));
        // Polling in small steps must not lose the fractional progress.
        for _ in 0..33 {
            clock.advance_millis(10);
            assert!(!limiter.try_acquire("a"));
        }
        clock.advance_millis(4); // 334 ms total: 1.002 tokens.
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn refill_is_exact_over_many_small_steps() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 100, 7);
        assert_eq!(acquire_n(&limiter, "a", 100), 100);
        let mut acquired = 0;
        for _ in 0..10_000 {
            clock.advance_millis(1);
            acquired += acquire_n(&limiter, "a", 1);
        }
        // 10 s at 7 tokens/s.
        assert_eq!(acquired, 70);
    }

    #[test]
    fn refill_never_exceeds_capacity() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 3, 100);
        assert!(limiter.try_acquire("a"));
        clock.advance_millis(60_000);
        assert_eq!(acquire_n(&limiter, "a", 10), 3);
    }

    #[test]
    fn huge_elapsed_time_does_not_overflow() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), u32::MAX, u32::MAX);
        assert!(limiter.try_acquire("a"));
        clock.advance_millis(u64::MAX / 2);
        assert!(limiter.try_acquire("a"));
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
    fn zero_refill_never_refills() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 2, 0);
        assert_eq!(acquire_n(&limiter, "a", 2), 2);
        clock.advance_millis(1_000_000);
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn clock_going_backwards_does_not_grant_extra_tokens() {
        let clock = SettableClock::default();
        clock.set(10_000);
        let limiter = RateLimiter::new(clock.clone(), 1, 1);
        assert!(limiter.try_acquire("a"));

        clock.set(5_000);
        assert!(!limiter.try_acquire("a"));
        // Back to the original time: still no time has passed for the bucket.
        clock.set(10_000);
        assert!(!limiter.try_acquire("a"));
        clock.set(11_000);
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
    fn concurrent_acquires_with_advancing_clock_match_refill() {
        const THREADS: usize = 8;
        const STEPS: u64 = 200;

        let clock = ManualClock::new();
        let limiter = Arc::new(RateLimiter::new(clock.clone(), 10, 100));
        let granted = Arc::new(AtomicUsize::new(0));
        let handles: Vec<_> = (0..THREADS)
            .map(|_| {
                let limiter = Arc::clone(&limiter);
                let granted = Arc::clone(&granted);
                thread::spawn(move || {
                    for _ in 0..5_000 {
                        if limiter.try_acquire("shared") {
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
        for handle in handles {
            handle.join().unwrap();
        }
        // Initial capacity plus at most 100 tokens/s over 2 s.
        assert!(granted.load(Ordering::Relaxed) <= 10 + 200);
    }

    #[test]
    fn limiter_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<RateLimiter<ManualClock>>();
        assert_send_sync::<RateLimiter<crate::clock::SystemClock>>();
    }
}
