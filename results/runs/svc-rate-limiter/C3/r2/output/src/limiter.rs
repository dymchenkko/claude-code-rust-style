//! Token-bucket rate limiter keyed by string.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use crate::clock::Clock;

/// Bucket levels are stored in thousandths of a token.
///
/// Clocks report milliseconds, so with this scale a refill rate of `r` tokens
/// per second adds exactly `r` milli-tokens per elapsed millisecond. This keeps
/// fractional refill exact with integer arithmetic (no float drift).
const MILLI: u64 = 1_000;

/// Limits how often each key may act, using one token bucket per key.
///
/// Every key starts with a full bucket of `capacity` tokens. Buckets regain
/// `refill_per_second` tokens per second, accumulating fractions of a token,
/// and never exceed `capacity`.
///
/// Cloning is cheap and clones share state, so one limiter can be used from
/// many threads at once. If the clock moves backwards (possible with
/// [`SystemClock`](crate::clock::SystemClock)), no refill happens until it
/// passes the latest time already observed.
///
/// Buckets are kept for every key seen. When keys come from untrusted input,
/// call [`prune`](Self::prune) periodically to bound memory use.
///
/// # Examples
///
/// ```
/// use ratelimit::RateLimiter;
/// use ratelimit::clock::SystemClock;
///
/// let limiter = RateLimiter::new(SystemClock, 10, 5);
/// let handler_copy = limiter.clone();
///
/// assert!(handler_copy.try_acquire("api-token"));
/// ```
pub struct RateLimiter<C> {
    inner: Arc<Inner<C>>,
}

struct Inner<C> {
    clock: C,
    /// Full bucket level in milli-tokens.
    capacity: u64,
    /// Milli-tokens added per elapsed millisecond.
    refill_per_milli: u64,
    buckets: Mutex<HashMap<Box<str>, Bucket>>,
}

#[derive(Debug)]
struct Bucket {
    /// Current level in milli-tokens.
    level: u64,
    /// Latest clock reading applied to this bucket.
    updated_at: u64,
}

impl Bucket {
    /// Adds the refill accrued up to `now`, saturating at `capacity`.
    fn refill(&mut self, now: u64, capacity: u64, rate: u64) {
        // `saturating_sub` treats a stale or backwards reading as zero elapsed time.
        let elapsed = now.saturating_sub(self.updated_at);
        self.level = self
            .level
            .saturating_add(elapsed.saturating_mul(rate))
            .min(capacity);
        self.updated_at = self.updated_at.max(now);
    }
}

impl<C: Clock> RateLimiter<C> {
    /// Creates a limiter where each key may burst `capacity` actions.
    ///
    /// Buckets refill at `refill_per_second` tokens per second. A `capacity`
    /// of zero rejects every request; a `refill_per_second` of zero means
    /// each key gets `capacity` actions in total.
    pub fn new(clock: C, capacity: u32, refill_per_second: u32) -> Self {
        Self {
            inner: Arc::new(Inner {
                clock,
                capacity: u64::from(capacity) * MILLI,
                refill_per_milli: u64::from(refill_per_second),
                buckets: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// Takes one token from `key`'s bucket, returning whether one was available.
    ///
    /// Returns `false` and leaves the bucket unchanged when it holds less
    /// than one whole token.
    ///
    /// # Panics
    ///
    /// Panics if the internal lock is poisoned, which only happens if another
    /// thread panicked while holding it.
    pub fn try_acquire(&self, key: impl AsRef<str>) -> bool {
        let key = key.as_ref();
        let inner = &*self.inner;
        // Read the clock outside the lock to keep the critical section short.
        let now = inner.clock.now_millis();
        let mut buckets = inner.buckets.lock().expect("rate limiter lock poisoned");

        let bucket = if let Some(bucket) = buckets.get_mut(key) {
            bucket.refill(now, inner.capacity, inner.refill_per_milli);
            bucket
        } else {
            buckets.entry(key.into()).or_insert(Bucket {
                level: inner.capacity,
                updated_at: now,
            })
        };

        if bucket.level >= MILLI {
            bucket.level -= MILLI;
            true
        } else {
            false
        }
    }

    /// Drops buckets that have refilled to capacity, returning how many were removed.
    ///
    /// A full bucket behaves exactly like a key that was never seen, so this
    /// never changes limiting decisions; it only frees memory. Suitable for
    /// calling from a periodic background job.
    ///
    /// # Panics
    ///
    /// Panics if the internal lock is poisoned, which only happens if another
    /// thread panicked while holding it.
    #[expect(
        clippy::must_use_candidate,
        reason = "called for its side effect; the count is informational"
    )]
    pub fn prune(&self) -> usize {
        let inner = &*self.inner;
        let now = inner.clock.now_millis();
        let mut buckets = inner.buckets.lock().expect("rate limiter lock poisoned");
        let before = buckets.len();
        buckets.retain(|_, bucket| {
            bucket.refill(now, inner.capacity, inner.refill_per_milli);
            bucket.level < inner.capacity
        });
        before - buckets.len()
    }

    /// Returns the number of keys currently tracked.
    ///
    /// # Panics
    ///
    /// Panics if the internal lock is poisoned, which only happens if another
    /// thread panicked while holding it.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner
            .buckets
            .lock()
            .expect("rate limiter lock poisoned")
            .len()
    }

    /// Returns `true` if no keys are currently tracked.
    ///
    /// # Panics
    ///
    /// Panics if the internal lock is poisoned, which only happens if another
    /// thread panicked while holding it.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<C> Clone for RateLimiter<C> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<C> fmt::Debug for RateLimiter<C> {
    // Keys are client credentials such as API tokens, so they are never printed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RateLimiter")
            .field("capacity", &(self.inner.capacity / MILLI))
            .field("refill_per_second", &self.inner.refill_per_milli)
            .finish_non_exhaustive()
    }
}
