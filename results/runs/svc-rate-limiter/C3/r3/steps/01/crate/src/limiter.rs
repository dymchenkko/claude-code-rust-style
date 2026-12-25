//! Token-bucket rate limiting keyed by client identifier.

use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::BuildHasher;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::clock::Clock;

/// Number of independently locked partitions of the key space.
///
/// Concurrent callers only contend when their keys land in the same shard.
/// A power of two keeps shard selection cheap; raising it reduces contention
/// at the cost of a few more (empty) maps per limiter.
const SHARDS: usize = 16;

/// Bucket contents are stored in thousandths of a token.
///
/// The clock has millisecond resolution, so `elapsed_ms * refill_per_second`
/// is exactly the refill in milli-tokens and fractional refill accumulates
/// without rounding loss.
const MILLI: u64 = 1_000;

/// Limits how often each key may act, using one token bucket per key.
///
/// Every key starts with a full bucket of `capacity` tokens. Each successful
/// [`try_acquire`](Self::try_acquire) removes one token, and buckets regain
/// `refill_per_second` tokens per second (fractions accumulate), never
/// exceeding `capacity`.
///
/// `RateLimiter` is cheap to [`Clone`]: clones share the same buckets, so one
/// instance created at startup can be handed to HTTP middleware threads and
/// background jobs alike. It is `Send + Sync` and may be used from any number
/// of threads concurrently.
///
/// If the clock moves backwards (possible with a wall clock), no tokens are
/// refilled until it catches up again; tokens are never removed by it.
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
/// assert!(limiter.try_acquire("token-b")); // keys are independent
///
/// clock.advance_millis(1_000);
/// assert!(limiter.try_acquire("token-a"));
/// ```
pub struct RateLimiter<C> {
    inner: Arc<Inner<C>>,
}

struct Inner<C> {
    clock: C,
    /// Bucket capacity in milli-tokens.
    capacity: u64,
    /// Refill rate in milli-tokens per millisecond (equal to tokens per second).
    refill_per_ms: u64,
    hasher: RandomState,
    shards: [Mutex<HashMap<String, Bucket>>; SHARDS],
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    /// Available milli-tokens.
    tokens: u64,
    /// Clock reading at which `tokens` was last brought up to date.
    updated: u64,
}

impl Bucket {
    /// Adds the refill accrued up to `now`, capped at `capacity`.
    fn refill(&mut self, now: u64, capacity: u64, refill_per_ms: u64) {
        if now <= self.updated {
            return;
        }
        let gained = (now - self.updated).saturating_mul(refill_per_ms);
        self.tokens = self.tokens.saturating_add(gained).min(capacity);
        self.updated = now;
    }
}

impl<C: Clock> RateLimiter<C> {
    /// Creates a limiter allowing `capacity` bursts, refilled at `refill_per_second`.
    ///
    /// A `capacity` of zero rejects every request; a `refill_per_second` of
    /// zero means each key gets `capacity` acquisitions in total.
    pub fn new(clock: C, capacity: u32, refill_per_second: u32) -> Self {
        Self {
            inner: Arc::new(Inner {
                clock,
                capacity: u64::from(capacity) * MILLI,
                refill_per_ms: u64::from(refill_per_second),
                hasher: RandomState::new(),
                shards: std::array::from_fn(|_| Mutex::new(HashMap::new())),
            }),
        }
    }

    /// Takes one token from `key`'s bucket, returning whether one was available.
    ///
    /// Returns `false` without changing the bucket if it holds less than one
    /// whole token.
    pub fn try_acquire(&self, key: impl AsRef<str>) -> bool {
        let key = key.as_ref();
        let inner = &*self.inner;
        let mut shard = inner.shard(key);
        // Read the clock under the lock so updates to a bucket observe
        // non-decreasing timestamps.
        let now = inner.clock.now_millis();

        let bucket = if let Some(bucket) = shard.get_mut(key) {
            bucket.refill(now, inner.capacity, inner.refill_per_ms);
            bucket
        } else {
            shard.entry(key.to_owned()).or_insert(Bucket {
                tokens: inner.capacity,
                updated: now,
            })
        };

        if bucket.tokens >= MILLI {
            bucket.tokens -= MILLI;
            true
        } else {
            false
        }
    }

    /// Forgets keys whose buckets have refilled completely.
    ///
    /// A full bucket behaves exactly like a key that was never seen, so this
    /// never changes the outcome of later [`try_acquire`](Self::try_acquire)
    /// calls. It only bounds memory use; call it periodically (e.g. from a
    /// background job) when the set of keys is large or unbounded.
    pub fn prune(&self) {
        let inner = &*self.inner;
        for shard in &inner.shards {
            let mut shard = lock(shard);
            let now = inner.clock.now_millis();
            shard.retain(|_, bucket| {
                bucket.refill(now, inner.capacity, inner.refill_per_ms);
                bucket.tokens < inner.capacity
            });
        }
    }

    /// Returns the number of keys currently tracked.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.shards.iter().map(|s| lock(s).len()).sum()
    }

    /// Returns `true` if no keys are currently tracked.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.shards.iter().all(|s| lock(s).is_empty())
    }
}

impl<C> Inner<C> {
    fn shard(&self, key: &str) -> MutexGuard<'_, HashMap<String, Bucket>> {
        // Truncation is intended: only the low bits select the shard.
        #[expect(clippy::cast_possible_truncation, reason = "only low bits are used")]
        let index = self.hasher.hash_one(key) as usize % SHARDS;
        lock(&self.shards[index])
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // No user code runs while a shard is locked, so poisoning means a bug here.
    mutex
        .lock()
        .expect("rate limiter shard poisoned by an earlier panic")
}

impl<C> Clone for RateLimiter<C> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<C> fmt::Debug for RateLimiter<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Keys are client credentials and must not be printed.
        f.debug_struct("RateLimiter")
            .field("capacity", &(self.inner.capacity / MILLI))
            .field("refill_per_second", &self.inner.refill_per_ms)
            .finish_non_exhaustive()
    }
}
