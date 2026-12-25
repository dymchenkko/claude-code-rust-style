//! Token-bucket rate limiter keyed by client identifier.

use std::collections::HashMap;
use std::fmt;
use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::clock::{Clock, SystemClock};

/// Number of independently locked shards. Requests for different keys usually land on
/// different shards, so they rarely contend for the same lock.
const SHARD_COUNT: usize = 32;

/// Bucket levels are stored in thousandths of a token. With time measured in
/// milliseconds, a refill rate of `r` tokens per second is then exactly `r`
/// milli-tokens per millisecond, so fractional refill accumulates without any
/// floating-point rounding.
const MILLI_TOKENS_PER_TOKEN: u64 = 1_000;

/// Limits how often each client key may perform an action, using one token bucket per key.
///
/// Every key starts with a full bucket of `capacity` tokens. Each successful
/// [`try_acquire`](Self::try_acquire) takes one token, and each bucket regains
/// `refill_per_second` tokens per second (fractions of a token accumulate), never holding
/// more than `capacity`.
///
/// # Sharing
///
/// `RateLimiter` is [`Send`] + [`Sync`] and cheap to [`Clone`]: clones share the same
/// buckets. Create it once at startup and hand a clone to each component (HTTP middleware,
/// job scheduler, …); all of them see and enforce the same limits.
///
/// # Memory
///
/// One bucket is kept for every key that has been seen and is not currently full. A full
/// bucket behaves exactly like a key that was never seen, so call
/// [`prune`](Self::prune) periodically (for example from the background scheduler) to
/// drop such buckets and keep memory bounded by the number of recently active keys.
///
/// # Clock behavior
///
/// Time is read from the supplied [`Clock`]. If the clock steps backwards (as a wall clock
/// can), affected buckets are re-anchored to the new time without gaining any tokens, so
/// a backward jump never grants extra requests and never stalls refill.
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
/// assert!(limiter.try_acquire("alice"));
/// assert!(limiter.try_acquire("alice"));
/// assert!(!limiter.try_acquire("alice")); // bucket empty
/// assert!(limiter.try_acquire("bob")); // other keys are independent
///
/// clock.advance_millis(1_000);
/// assert!(limiter.try_acquire("alice")); // one token refilled
/// ```
pub struct RateLimiter<C = SystemClock> {
    inner: Arc<Inner<C>>,
}

struct Inner<C> {
    clock: C,
    capacity: u32,
    refill_per_second: u32,
    shard_hasher: RandomState,
    shards: Box<[Mutex<HashMap<String, Bucket>>]>,
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    /// Current level in milli-tokens; never exceeds the capacity in milli-tokens.
    milli_tokens: u64,
    /// Clock reading at which `milli_tokens` was last brought up to date.
    updated_at_millis: u64,
}

impl Bucket {
    /// Credits the tokens earned between the last update and `now_millis`.
    fn refill(&mut self, now_millis: u64, refill_per_second: u32, capacity_milli: u64) {
        if let Some(elapsed) = now_millis.checked_sub(self.updated_at_millis) {
            let earned = elapsed.saturating_mul(u64::from(refill_per_second));
            self.milli_tokens = self.milli_tokens.saturating_add(earned).min(capacity_milli);
        }
        // On a backward clock step `checked_sub` fails: re-anchor without crediting tokens.
        self.updated_at_millis = now_millis;
    }
}

impl<C: Clock> RateLimiter<C> {
    /// Creates a limiter where every key may burst up to `capacity` actions and regains
    /// `refill_per_second` actions per second.
    ///
    /// A `capacity` of 0 rejects every request; a `refill_per_second` of 0 means each key
    /// gets `capacity` actions in total and never more.
    #[must_use]
    pub fn new(clock: C, capacity: u32, refill_per_second: u32) -> Self {
        let shards = (0..SHARD_COUNT)
            .map(|_| Mutex::new(HashMap::new()))
            .collect();
        Self {
            inner: Arc::new(Inner {
                clock,
                capacity,
                refill_per_second,
                shard_hasher: RandomState::new(),
                shards,
            }),
        }
    }

    /// Takes one token from `key`'s bucket and returns `true`, or returns `false` without
    /// taking anything if the bucket is empty.
    #[must_use = "the request must be rejected when this returns false"]
    pub fn try_acquire(&self, key: &str) -> bool {
        let inner = &*self.inner;
        if inner.capacity == 0 {
            return false;
        }
        let capacity_milli = inner.capacity_milli();
        let mut shard = inner.shard_for(key);
        // Read the clock while holding the shard lock so that, for a monotonic clock,
        // every bucket observes non-decreasing times.
        let now = inner.clock.now_millis();

        if let Some(bucket) = shard.get_mut(key) {
            bucket.refill(now, inner.refill_per_second, capacity_milli);
            if bucket.milli_tokens < MILLI_TOKENS_PER_TOKEN {
                return false;
            }
            bucket.milli_tokens -= MILLI_TOKENS_PER_TOKEN;
            return true;
        }

        // Unseen keys start full; record the bucket with the token just taken.
        shard.insert(
            key.to_owned(),
            Bucket {
                milli_tokens: capacity_milli - MILLI_TOKENS_PER_TOKEN,
                updated_at_millis: now,
            },
        );
        true
    }

    /// Drops the buckets of keys whose bucket has refilled completely.
    ///
    /// This never changes the outcome of any later [`try_acquire`](Self::try_acquire),
    /// because a key without a bucket starts full. It only frees memory held for keys that
    /// are no longer active.
    pub fn prune(&self) {
        let inner = &*self.inner;
        let capacity_milli = inner.capacity_milli();
        for shard in &inner.shards {
            let mut shard = lock(shard);
            let now = inner.clock.now_millis();
            shard.retain(|_, bucket| {
                bucket.refill(now, inner.refill_per_second, capacity_milli);
                bucket.milli_tokens < capacity_milli
            });
        }
    }

    /// Returns the number of keys for which a bucket is currently stored.
    ///
    /// Intended for metrics and diagnostics; the value may be stale by the time it is used
    /// if other threads are using the limiter concurrently.
    #[must_use]
    pub fn tracked_keys(&self) -> usize {
        self.inner
            .shards
            .iter()
            .map(|shard| lock(shard).len())
            .sum()
    }

    /// Returns the maximum number of tokens a bucket can hold.
    #[must_use]
    pub fn capacity(&self) -> u32 {
        self.inner.capacity
    }

    /// Returns the number of tokens each bucket regains per second.
    #[must_use]
    pub fn refill_per_second(&self) -> u32 {
        self.inner.refill_per_second
    }
}

impl<C> Inner<C> {
    fn capacity_milli(&self) -> u64 {
        u64::from(self.capacity) * MILLI_TOKENS_PER_TOKEN
    }

    fn shard_for(&self, key: &str) -> MutexGuard<'_, HashMap<String, Bucket>> {
        // The modulo result is below SHARD_COUNT, so the cast cannot truncate.
        #[expect(clippy::cast_possible_truncation, reason = "value is < SHARD_COUNT")]
        let index = (self.shard_hasher.hash_one(key) % SHARD_COUNT as u64) as usize;
        lock(&self.shards[index])
    }
}

/// Locks a shard, recovering from poisoning.
///
/// Critical sections only perform non-panicking arithmetic and map operations, so a
/// poisoned lock (a panic in another thread, e.g. allocation failure) never leaves a shard
/// in an inconsistent state; continuing is safe and keeps the limiter available.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<C> Clone for RateLimiter<C> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

/// Keys are typically credentials (API tokens), so they are deliberately not printed.
impl<C> fmt::Debug for RateLimiter<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RateLimiter")
            .field("capacity", &self.inner.capacity)
            .field("refill_per_second", &self.inner.refill_per_second)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use std::thread;

    use super::*;
    use crate::clock::ManualClock;

    fn limiter(capacity: u32, refill_per_second: u32) -> (ManualClock, RateLimiter<ManualClock>) {
        let clock = ManualClock::new();
        (
            clock.clone(),
            RateLimiter::new(clock, capacity, refill_per_second),
        )
    }

    fn drain(limiter: &RateLimiter<impl Clock>, key: &str) -> usize {
        std::iter::from_fn(|| limiter.try_acquire(key).then_some(())).count()
    }

    #[test]
    fn new_key_starts_with_full_bucket() {
        let (_, limiter) = limiter(5, 1);
        assert_eq!(drain(&limiter, "a"), 5);
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn keys_are_independent() {
        let (_, limiter) = limiter(2, 1);
        assert_eq!(drain(&limiter, "a"), 2);
        assert_eq!(drain(&limiter, "b"), 2);
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn failed_acquire_takes_nothing() {
        let (clock, limiter) = limiter(1, 1);
        assert!(limiter.try_acquire("a"));
        clock.advance_millis(500);
        for _ in 0..10 {
            assert!(!limiter.try_acquire("a"));
        }
        clock.advance_millis(500);
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn refills_at_configured_rate() {
        let (clock, limiter) = limiter(10, 4);
        assert_eq!(drain(&limiter, "a"), 10);
        clock.advance_millis(1_000);
        assert_eq!(drain(&limiter, "a"), 4);
    }

    #[test]
    fn fractional_refill_accumulates() {
        let (clock, limiter) = limiter(1, 1);
        assert!(limiter.try_acquire("a"));
        for _ in 0..9 {
            clock.advance_millis(100);
            assert!(!limiter.try_acquire("a"));
        }
        clock.advance_millis(100);
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn sub_millisecond_rates_accumulate() {
        // 3 tokens/s = one token every 333.33 ms. Capacity 2 so the bucket never caps
        // (which would discard the fraction).
        let (clock, limiter) = limiter(2, 3);
        assert_eq!(drain(&limiter, "a"), 2);
        clock.advance_millis(333);
        assert!(!limiter.try_acquire("a"));
        clock.advance_millis(1);
        assert!(limiter.try_acquire("a"));
        // The leftover 0.002 tokens carry over, so the next token arrives after 333 ms
        // rather than 334 ms.
        clock.advance_millis(332);
        assert!(!limiter.try_acquire("a"));
        clock.advance_millis(1);
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn refill_never_exceeds_capacity() {
        let (clock, limiter) = limiter(3, 100);
        assert!(limiter.try_acquire("a"));
        clock.advance_millis(60 * 60 * 1_000);
        assert_eq!(drain(&limiter, "a"), 3);
    }

    #[test]
    fn zero_capacity_rejects_everything() {
        let (clock, limiter) = limiter(0, 10);
        assert!(!limiter.try_acquire("a"));
        clock.advance_millis(10_000);
        assert!(!limiter.try_acquire("a"));
        assert_eq!(limiter.tracked_keys(), 0);
    }

    #[test]
    fn zero_refill_never_refills() {
        let (clock, limiter) = limiter(2, 0);
        assert_eq!(drain(&limiter, "a"), 2);
        clock.advance_millis(u64::MAX / 2);
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn extreme_values_do_not_overflow() {
        let (clock, limiter) = limiter(u32::MAX, u32::MAX);
        assert!(limiter.try_acquire("a"));
        clock.advance_millis(u64::MAX);
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn clones_share_state() {
        let (_, limiter) = limiter(2, 1);
        let other = limiter.clone();
        assert!(limiter.try_acquire("a"));
        assert!(other.try_acquire("a"));
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn prune_drops_only_full_buckets() {
        let (clock, limiter) = limiter(2, 1);
        assert!(limiter.try_acquire("a"));
        assert!(limiter.try_acquire("b"));
        assert!(limiter.try_acquire("b"));
        assert_eq!(limiter.tracked_keys(), 2);

        clock.advance_millis(1_000);
        limiter.prune();
        // "a" is full again; "b" has 1 of 2 tokens.
        assert_eq!(limiter.tracked_keys(), 1);
        assert_eq!(drain(&limiter, "a"), 2);
        assert_eq!(drain(&limiter, "b"), 1);
    }

    /// A clock whose time can be set freely, including backwards.
    #[derive(Default)]
    struct SettableClock(AtomicU64);

    impl Clock for SettableClock {
        fn now_millis(&self) -> u64 {
            self.0.load(Ordering::SeqCst)
        }
    }

    #[test]
    fn backward_clock_step_grants_nothing_and_does_not_stall() {
        let limiter = RateLimiter::new(SettableClock::default(), 1, 1);
        let set = |t| limiter.inner.clock.0.store(t, Ordering::SeqCst);

        set(10_000);
        assert!(limiter.try_acquire("a"));
        set(5_000); // clock steps back 5 s
        assert!(!limiter.try_acquire("a"));
        set(5_999);
        assert!(!limiter.try_acquire("a"));
        set(6_000); // a full second after the step: refilled
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn concurrent_acquires_never_exceed_capacity() {
        const CAPACITY: u32 = 10_000;
        let (_, limiter) = limiter(CAPACITY, 1);
        let granted = AtomicUsize::new(0);

        thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for _ in 0..2_000 {
                        if limiter.try_acquire("shared") {
                            granted.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                });
            }
        });

        assert_eq!(granted.load(Ordering::Relaxed), CAPACITY as usize);
    }

    #[test]
    fn usable_across_threads_and_components() {
        fn assert_send_sync_static<T: Send + Sync + 'static>() {}
        assert_send_sync_static::<RateLimiter>();
        assert_send_sync_static::<RateLimiter<ManualClock>>();

        let (_, limiter) = limiter(1, 1);
        let for_scheduler = limiter.clone();
        thread::spawn(move || assert!(for_scheduler.try_acquire("job")))
            .join()
            .unwrap();
        assert!(!limiter.try_acquire("job"));
    }

    #[test]
    fn debug_does_not_expose_keys() {
        let (_, limiter) = limiter(1, 1);
        assert!(limiter.try_acquire("secret-token"));
        let printed = format!("{limiter:?}");
        assert!(!printed.contains("secret-token"));
        assert!(printed.contains("capacity"));
    }
}
