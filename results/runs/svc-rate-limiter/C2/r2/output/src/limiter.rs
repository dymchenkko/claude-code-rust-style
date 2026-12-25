//! Token-bucket rate limiter keyed by client identifier.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::clock::Clock;

/// Token amounts are stored in thousandths of a token.
///
/// The clock has millisecond resolution, so a refill of `r` tokens per second
/// adds exactly `r` milli-tokens per elapsed millisecond. Fractional refill
/// therefore accumulates exactly, with no floating-point drift.
const MILLI: u64 = 1_000;

/// State of a single key's bucket.
#[derive(Debug, Clone, Copy)]
struct Bucket {
    /// Available tokens, in milli-tokens.
    milli_tokens: u64,
    /// Clock reading at which `milli_tokens` was last brought up to date.
    updated_at: u64,
}

/// Limits how often each client key may perform an action, using one token
/// bucket per key.
///
/// Every key starts with a full bucket of `capacity` tokens. Each successful
/// [`try_acquire`](Self::try_acquire) removes one token, and every bucket
/// regains `refill_per_second` tokens per second (fractional refill
/// accumulates) up to `capacity`.
///
/// The limiter is [`Send`] and [`Sync`] and all operations take `&self`, so a
/// single instance can be shared between threads, for example by wrapping it
/// in an [`Arc`](std::sync::Arc) or storing it in a `static`.
///
/// # Examples
///
/// ```
/// use ratelimit::RateLimiter;
/// use ratelimit::clock::ManualClock;
///
/// let clock = ManualClock::new();
/// let limiter = RateLimiter::new(clock.clone(), 2, 1);
///
/// assert!(limiter.try_acquire("token-a"));
/// assert!(limiter.try_acquire("token-a"));
/// assert!(!limiter.try_acquire("token-a"));
///
/// // Other keys have their own bucket.
/// assert!(limiter.try_acquire("token-b"));
///
/// // One token comes back after a second.
/// clock.advance_millis(1_000);
/// assert!(limiter.try_acquire("token-a"));
/// assert!(!limiter.try_acquire("token-a"));
/// ```
pub struct RateLimiter<C> {
    clock: C,
    capacity_milli: u64,
    /// Milli-tokens regained per elapsed millisecond (equals tokens per second).
    refill_milli_per_ms: u64,
    capacity: u32,
    refill_per_second: u32,
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl<C: Clock> RateLimiter<C> {
    /// Creates a limiter where each key may burst up to `capacity` actions and
    /// regains `refill_per_second` tokens per second.
    ///
    /// A `capacity` of zero rejects every request; a `refill_per_second` of
    /// zero means a key's tokens are never replenished.
    pub fn new(clock: C, capacity: u32, refill_per_second: u32) -> Self {
        Self {
            clock,
            capacity_milli: u64::from(capacity) * MILLI,
            refill_milli_per_ms: u64::from(refill_per_second),
            capacity,
            refill_per_second,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Takes one token from `key`'s bucket.
    ///
    /// Returns `true` if a token was available and has been consumed, or
    /// `false` if the bucket is empty, in which case nothing is taken.
    pub fn try_acquire(&self, key: &str) -> bool {
        let mut buckets = self.lock();
        // Read the clock while holding the lock so that updates to a bucket
        // observe non-decreasing timestamps across threads.
        let now = self.clock.now_millis();

        // Look up before inserting so existing keys don't allocate.
        if let Some(bucket) = buckets.get_mut(key) {
            self.refill(bucket, now);
            return take_one(bucket);
        }

        let mut bucket = Bucket {
            milli_tokens: self.capacity_milli,
            updated_at: now,
        };
        let acquired = take_one(&mut bucket);
        buckets.insert(key.to_owned(), bucket);
        acquired
    }

    /// Forgets every key whose bucket has refilled to capacity.
    ///
    /// A full bucket behaves exactly like a key that has never been seen, so
    /// this does not change the outcome of any future call. It bounds memory
    /// use to the keys active within roughly the last
    /// `capacity / refill_per_second` seconds, and is intended to be called
    /// periodically, for example from a background job.
    ///
    /// If `refill_per_second` is zero, buckets that were never drawn from
    /// are still removed, but drained ones are kept since they never refill.
    pub fn purge_full(&self) {
        let mut buckets = self.lock();
        let now = self.clock.now_millis();
        buckets.retain(|_, bucket| {
            self.refill(bucket, now);
            bucket.milli_tokens < self.capacity_milli
        });
    }

    /// Returns the burst capacity of each bucket, in tokens.
    #[must_use]
    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Returns the number of tokens each bucket regains per second.
    #[must_use]
    pub fn refill_per_second(&self) -> u32 {
        self.refill_per_second
    }

    /// Brings `bucket` up to date with the time `now`.
    fn refill(&self, bucket: &mut Bucket, now: u64) {
        // A wall clock may step backwards; treat that as no time passing
        // rather than as a huge forward jump, and keep the later timestamp.
        if now <= bucket.updated_at {
            return;
        }
        let elapsed = now - bucket.updated_at;
        let gained = elapsed.saturating_mul(self.refill_milli_per_ms);
        bucket.milli_tokens = bucket
            .milli_tokens
            .saturating_add(gained)
            .min(self.capacity_milli);
        bucket.updated_at = now;
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Bucket>> {
        // The critical sections cannot leave the map in an inconsistent
        // state, so a poisoned lock is safe to keep using.
        self.buckets.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Removes one whole token from `bucket` if available.
fn take_one(bucket: &mut Bucket) -> bool {
    if bucket.milli_tokens >= MILLI {
        bucket.milli_tokens -= MILLI;
        true
    } else {
        false
    }
}

impl<C> fmt::Debug for RateLimiter<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Keys are typically secrets such as API tokens, so only the number
        // of tracked keys is shown.
        let tracked_keys = self
            .buckets
            .lock()
            .map_or_else(|e| e.into_inner().len(), |b| b.len());
        f.debug_struct("RateLimiter")
            .field("capacity", &self.capacity)
            .field("refill_per_second", &self.refill_per_second)
            .field("tracked_keys", &tracked_keys)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use super::*;
    use crate::clock::{ManualClock, SystemClock};

    fn drain(limiter: &RateLimiter<ManualClock>, key: &str) -> usize {
        std::iter::from_fn(|| limiter.try_acquire(key).then_some(())).count()
    }

    #[test]
    fn starts_full_then_rejects() {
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
    fn refills_over_time() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 5, 2);
        assert_eq!(drain(&limiter, "a"), 5);

        clock.advance_millis(1_000);
        assert_eq!(drain(&limiter, "a"), 2);
    }

    #[test]
    fn fractional_refill_accumulates() {
        let clock = ManualClock::new();
        // One token every 333.33... ms.
        let limiter = RateLimiter::new(clock.clone(), 2, 3);
        assert_eq!(drain(&limiter, "a"), 2);

        for _ in 0..3 {
            clock.advance_millis(111);
            assert!(!limiter.try_acquire("a"));
        }
        // 444 ms total => 1.332 tokens.
        clock.advance_millis(111);
        assert!(limiter.try_acquire("a"));
        // 0.332 left; 0.668 more needs 223 ms.
        clock.advance_millis(222);
        assert!(!limiter.try_acquire("a"));
        clock.advance_millis(1);
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn rejected_attempts_do_not_consume() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 1, 1);
        assert!(limiter.try_acquire("a"));
        for _ in 0..10 {
            clock.advance_millis(50);
            assert!(!limiter.try_acquire("a"));
        }
        clock.advance_millis(500);
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn never_exceeds_capacity() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 3, 10);
        assert!(limiter.try_acquire("a"));
        clock.advance_millis(3_600_000);
        assert_eq!(drain(&limiter, "a"), 3);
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
    fn zero_capacity_rejects_everything() {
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
        clock.advance_millis(u64::MAX / 2);
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn purge_full_removes_only_full_buckets() {
        let clock = ManualClock::new();
        let limiter = RateLimiter::new(clock.clone(), 2, 1);
        assert_eq!(drain(&limiter, "a"), 2);
        assert!(limiter.try_acquire("b"));

        clock.advance_millis(1_000);
        limiter.purge_full();
        // "b" is full again and forgotten; "a" has 1 of 2 tokens and is kept.
        assert_eq!(limiter.lock().len(), 1);
        assert_eq!(drain(&limiter, "a"), 1);
        assert_eq!(drain(&limiter, "b"), 2);
    }

    #[test]
    fn debug_does_not_reveal_keys() {
        let limiter = RateLimiter::new(ManualClock::new(), 1, 1);
        limiter.try_acquire("secret-token");
        let shown = format!("{limiter:?}");
        assert!(!shown.contains("secret-token"));
        assert!(shown.contains("tracked_keys: 1"));
    }

    #[test]
    fn is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<RateLimiter<SystemClock>>();
        assert_send_sync::<RateLimiter<ManualClock>>();
    }

    #[test]
    fn concurrent_acquires_never_exceed_capacity() {
        const THREADS: usize = 16;
        const ATTEMPTS: usize = 1_000;
        const CAPACITY: u32 = 500;

        let limiter = Arc::new(RateLimiter::new(ManualClock::new(), CAPACITY, 1));
        let granted = Arc::new(AtomicUsize::new(0));

        let handles: Vec<_> = (0..THREADS)
            .map(|_| {
                let limiter = Arc::clone(&limiter);
                let granted = Arc::clone(&granted);
                thread::spawn(move || {
                    for _ in 0..ATTEMPTS {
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
    fn concurrent_purge_and_acquire() {
        let clock = ManualClock::new();
        let limiter = Arc::new(RateLimiter::new(clock.clone(), 10, 1_000));

        let purger = {
            let limiter = Arc::clone(&limiter);
            let clock = clock.clone();
            thread::spawn(move || {
                for _ in 0..1_000 {
                    clock.advance_millis(1);
                    limiter.purge_full();
                }
            })
        };
        let workers: Vec<_> = (0..4)
            .map(|i| {
                let limiter = Arc::clone(&limiter);
                thread::spawn(move || {
                    for n in 0..1_000 {
                        limiter.try_acquire(&format!("key-{i}-{}", n % 7));
                    }
                })
            })
            .collect();

        purger.join().unwrap();
        for worker in workers {
            worker.join().unwrap();
        }
    }
}
