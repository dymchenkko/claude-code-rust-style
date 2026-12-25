//! Token-bucket rate limiter keyed by client strings.

use std::collections::HashMap;
use std::fmt;
use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, Mutex, PoisonError};

use crate::clock::Clock;

/// Number of independently locked partitions of the key space.
///
/// The limiter is hit concurrently by many HTTP worker threads; splitting the
/// map lets requests for different keys proceed without contending on one
/// lock. 16 comfortably exceeds typical worker counts' contention needs while
/// keeping the per-limiter footprint small. Must be non-zero.
const SHARDS: usize = 16;

/// Token amounts are stored in thousandths of a token.
///
/// Clock resolution is one millisecond, so `refill_per_second` tokens per
/// second is exactly `refill_per_second` milli-tokens per millisecond. This
/// keeps fractional refill exact with integer arithmetic.
const MILLIS_PER_TOKEN: u64 = 1_000;

/// Shard size below which full buckets are never pruned.
///
/// Pruning scans the whole shard, so small shards skip it entirely. After a
/// prune, the next one happens once the shard has doubled, keeping the cost
/// amortized O(1) per newly inserted key.
const MIN_PRUNE_LEN: usize = 1_024;

/// Limits how often each client key may perform an action.
///
/// Every key owns a token bucket holding at most `capacity` tokens. A new key
/// starts with a full bucket. Each bucket regains `refill_per_second` tokens
/// per second; partial tokens accumulate, so a rate of 1 per second yields one
/// token after exactly 1000 ms, even if observed as 400 ms + 600 ms.
///
/// `RateLimiter` is cheap to [`Clone`]: clones share the same buckets, so a
/// single limiter created at startup can be handed to HTTP middleware and
/// background jobs alike. It is `Send + Sync` and safe to call from many
/// threads at once.
///
/// Keys whose buckets have refilled completely are forgotten automatically
/// (a full bucket is indistinguishable from a new key), so memory stays
/// proportional to recently active keys rather than every key ever seen.
///
/// A `capacity` of 0 rejects every request. A `refill_per_second` of 0 means
/// tokens never come back once spent.
///
/// # Examples
///
/// ```
/// use ratelimit::RateLimiter;
/// use ratelimit::clock::SystemClock;
///
/// let limiter = RateLimiter::new(SystemClock, 100, 10);
/// let for_middleware = limiter.clone();
/// std::thread::spawn(move || for_middleware.try_acquire("api-token"))
///     .join()
///     .unwrap();
/// ```
#[derive(Clone)]
pub struct RateLimiter {
    inner: Arc<Inner>,
}

struct Inner {
    clock: Box<dyn Clock>,
    /// Bucket capacity in milli-tokens.
    capacity: u64,
    /// Refill rate in milli-tokens per millisecond (= tokens per second).
    refill_per_milli: u64,
    /// Keys are untrusted client input, so the DoS-resistant default hasher
    /// is used deliberately.
    hasher: RandomState,
    shards: [Mutex<Shard>; SHARDS],
}

#[derive(Default)]
struct Shard {
    buckets: HashMap<Box<str>, Bucket>,
    /// Length at which the next prune of full buckets is attempted.
    prune_at: usize,
}

#[derive(Clone, Copy)]
struct Bucket {
    /// Available milli-tokens.
    tokens: u64,
    /// Clock time of the last refill.
    updated: u64,
}

impl Bucket {
    /// Adds tokens earned since the last update, capped at `capacity`.
    ///
    /// Tolerates clocks that step backwards (e.g. wall-clock adjustments) by
    /// neither refilling nor moving `updated` back.
    fn refill(&mut self, now: u64, capacity: u64, rate: u64) {
        if now > self.updated {
            let earned = (now - self.updated).saturating_mul(rate);
            self.tokens = self.tokens.saturating_add(earned).min(capacity);
            self.updated = now;
        }
    }
}

impl RateLimiter {
    /// Creates a limiter with buckets of `capacity` tokens refilled at `refill_per_second`.
    ///
    /// All time measurements are taken from `clock`.
    pub fn new(clock: impl Clock + 'static, capacity: u32, refill_per_second: u32) -> Self {
        Self {
            inner: Arc::new(Inner {
                clock: Box::new(clock),
                capacity: u64::from(capacity) * MILLIS_PER_TOKEN,
                refill_per_milli: u64::from(refill_per_second),
                hasher: RandomState::new(),
                shards: std::array::from_fn(|_| Mutex::default()),
            }),
        }
    }

    /// Takes one token from `key`'s bucket, returning whether one was available.
    ///
    /// Returns `false` without consuming anything if the bucket is empty.
    pub fn try_acquire(&self, key: impl AsRef<str>) -> bool {
        self.inner.try_acquire(key.as_ref())
    }
}

impl Inner {
    fn try_acquire(&self, key: &str) -> bool {
        if self.capacity < MILLIS_PER_TOKEN {
            return false;
        }

        let now = self.clock.now_millis();
        // Truncation is fine: only the low bits are needed to pick a shard.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "only low bits select a shard"
        )]
        let index = (self.hasher.hash_one(key) as usize) % SHARDS;
        // Nothing inside the critical section can leave a shard inconsistent,
        // so a poisoned lock is safe to keep using.
        let mut shard = self.shards[index]
            .lock()
            .unwrap_or_else(PoisonError::into_inner);

        if let Some(bucket) = shard.buckets.get_mut(key) {
            bucket.refill(now, self.capacity, self.refill_per_milli);
            return if bucket.tokens >= MILLIS_PER_TOKEN {
                bucket.tokens -= MILLIS_PER_TOKEN;
                true
            } else {
                false
            };
        }

        let bucket = Bucket {
            tokens: self.capacity - MILLIS_PER_TOKEN,
            updated: now,
        };
        shard.buckets.insert(key.into(), bucket);
        if shard.buckets.len() >= shard.prune_at.max(MIN_PRUNE_LEN) {
            self.prune(&mut shard, now);
        }
        true
    }

    /// Drops buckets that are full, as they behave exactly like absent keys.
    fn prune(&self, shard: &mut Shard, now: u64) {
        let (capacity, rate) = (self.capacity, self.refill_per_milli);
        shard.buckets.retain(|_, bucket| {
            bucket.refill(now, capacity, rate);
            bucket.tokens < capacity
        });
        shard.prune_at = shard.buckets.len().saturating_mul(2);
    }
}

impl fmt::Debug for RateLimiter {
    /// Shows configuration only; keys may be secrets such as API tokens.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RateLimiter")
            .field("capacity", &(self.inner.capacity / MILLIS_PER_TOKEN))
            .field("refill_per_second", &self.inner.refill_per_milli)
            .finish_non_exhaustive()
    }
}
