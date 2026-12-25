//! Per-key token-bucket rate limiting.

use std::collections::HashMap;
use std::fmt;
use std::hash::BuildHasher;
use std::hash::RandomState;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::clock::{Clock, SystemClock};

/// Token amounts are tracked in thousandths of a token so that fractional
/// refill (`elapsed_ms * tokens_per_second / 1000`) is exact integer math.
const MILLI: u64 = 1000;

/// Number of independently locked partitions of the key space. Spreads lock
/// contention when many threads call [`RateLimiter::try_acquire`] at once.
const SHARD_COUNT: usize = 16;

/// A shard is swept for reclaimable buckets once it holds at least this many.
const MIN_SWEEP_LEN: usize = 1024;

/// Limits how often each client key may perform an action, using one token
/// bucket per key.
///
/// Every key starts with a full bucket of `capacity` tokens. Each bucket
/// regains `refill_per_second` tokens per second (fractional refill
/// accumulates at millisecond resolution) and never holds more than
/// `capacity`.
///
/// The limiter is safe to share between threads: it is [`Send`] + [`Sync`],
/// and cloning it is cheap and yields a handle to the *same* buckets, so one
/// instance created at startup can be handed to HTTP middleware and background
/// jobs alike.
///
/// Memory stays proportional to the number of *recently active* keys: a bucket
/// that has refilled to capacity is indistinguishable from a brand-new key, so
/// such buckets are reclaimed automatically.
///
/// If the clock goes backwards (possible with [`SystemClock`]), buckets do not
/// refill until it has caught up again; no tokens are ever granted twice.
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
/// clock.advance_millis(1000);
/// assert!(limiter.try_acquire("token-a"));
/// ```
pub struct RateLimiter<C = SystemClock> {
    inner: Arc<Inner<C>>,
}

struct Inner<C> {
    clock: C,
    capacity_milli: u64,
    refill_per_second: u64,
    shard_selector: RandomState,
    shards: Box<[Mutex<Shard>]>,
}

#[derive(Default)]
struct Shard {
    buckets: HashMap<String, Bucket>,
    /// Sweep for reclaimable buckets when `buckets.len()` reaches this.
    next_sweep_len: usize,
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    tokens_milli: u64,
    last_refill_ms: u64,
}

impl<C: Clock> RateLimiter<C> {
    /// Creates a limiter where every key may burst up to `capacity` actions
    /// and then sustain `refill_per_second` actions per second.
    ///
    /// A `capacity` of `0` denies every request. A `refill_per_second` of `0`
    /// means each key gets `capacity` actions in total and never more.
    #[must_use]
    pub fn new(clock: C, capacity: u32, refill_per_second: u32) -> Self {
        let shards = (0..SHARD_COUNT)
            .map(|_| {
                Mutex::new(Shard {
                    buckets: HashMap::new(),
                    next_sweep_len: MIN_SWEEP_LEN,
                })
            })
            .collect();
        Self {
            inner: Arc::new(Inner {
                clock,
                capacity_milli: u64::from(capacity) * MILLI,
                refill_per_second: u64::from(refill_per_second),
                shard_selector: RandomState::new(),
                shards,
            }),
        }
    }

    /// Takes one token from `key`'s bucket.
    ///
    /// Returns `true` if a token was available and has been consumed, or
    /// `false` (consuming nothing) if the bucket is empty.
    #[must_use = "ignoring the result means the action is never actually limited"]
    pub fn try_acquire(&self, key: &str) -> bool {
        let inner = &*self.inner;
        if inner.capacity_milli == 0 {
            return false;
        }

        let now = inner.clock.now_millis();
        let mut shard = inner.shard_for(key);

        if let Some(bucket) = shard.buckets.get_mut(key) {
            inner.refill(bucket, now);
            return if bucket.tokens_milli >= MILLI {
                bucket.tokens_milli -= MILLI;
                true
            } else {
                false
            };
        }

        // Unknown key: its bucket is full, so this request always succeeds.
        if shard.buckets.len() >= shard.next_sweep_len {
            inner.sweep(&mut shard, now);
        }
        shard.buckets.insert(
            key.to_owned(),
            Bucket {
                tokens_milli: inner.capacity_milli - MILLI,
                last_refill_ms: now,
            },
        );
        true
    }
}

impl<C> Inner<C> {
    fn shard_for(&self, key: &str) -> MutexGuard<'_, Shard> {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "only the low bits are needed to pick a shard"
        )]
        let index = self.shard_selector.hash_one(key) as usize % self.shards.len();
        // Every critical section leaves the shard consistent, so a panic in
        // another thread while holding the lock does not invalidate the data.
        self.shards[index]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn refill(&self, bucket: &mut Bucket, now: u64) {
        // If the clock went backwards, keep the later timestamp so the
        // interval is not credited a second time once the clock catches up.
        if now > bucket.last_refill_ms {
            let earned = (now - bucket.last_refill_ms).saturating_mul(self.refill_per_second);
            bucket.tokens_milli = bucket
                .tokens_milli
                .saturating_add(earned)
                .min(self.capacity_milli);
            bucket.last_refill_ms = now;
        }
    }

    /// Drops buckets that are full again; they behave exactly like new keys.
    fn sweep(&self, shard: &mut Shard, now: u64) {
        shard.buckets.retain(|_, bucket| {
            self.refill(bucket, now);
            bucket.tokens_milli < self.capacity_milli
        });
        // Amortize: the next sweep happens only after the shard has grown
        // substantially, keeping `try_acquire` O(1) on average.
        shard.next_sweep_len = (shard.buckets.len() * 2).max(MIN_SWEEP_LEN);
    }
}

impl<C> Clone for RateLimiter<C> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

// Keys are typically API tokens, i.e. secrets, so they are never printed.
impl<C> fmt::Debug for RateLimiter<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RateLimiter")
            .field("capacity", &(self.inner.capacity_milli / MILLI))
            .field("refill_per_second", &self.inner.refill_per_second)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    fn limiter(capacity: u32, refill: u32) -> (ManualClock, RateLimiter<ManualClock>) {
        let clock = ManualClock::new();
        (clock.clone(), RateLimiter::new(clock, capacity, refill))
    }

    fn drain(limiter: &RateLimiter<ManualClock>, key: &str) -> usize {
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
    fn refills_over_time() {
        let (clock, limiter) = limiter(3, 2);
        assert_eq!(drain(&limiter, "a"), 3);
        clock.advance_millis(1000);
        assert_eq!(drain(&limiter, "a"), 2);
    }

    #[test]
    fn fractional_refill_accumulates() {
        let (clock, limiter) = limiter(10, 1);
        assert_eq!(drain(&limiter, "a"), 10);
        for _ in 0..3 {
            clock.advance_millis(300);
            assert!(!limiter.try_acquire("a"));
        }
        clock.advance_millis(100); // 1000 ms total
        assert!(limiter.try_acquire("a"));
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn fractional_refill_with_odd_rate() {
        // 3 tokens/s => one token every 333.33 ms.
        let (clock, limiter) = limiter(10, 3);
        assert_eq!(drain(&limiter, "a"), 10);
        clock.advance_millis(333);
        assert!(!limiter.try_acquire("a"));
        clock.advance_millis(1);
        assert!(limiter.try_acquire("a"));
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
    fn refill_never_exceeds_capacity() {
        let (clock, limiter) = limiter(3, 100);
        assert!(limiter.try_acquire("a"));
        clock.advance_millis(60 * 60 * 1000);
        assert_eq!(drain(&limiter, "a"), 3);
    }

    #[test]
    fn zero_capacity_denies_everything() {
        let (clock, limiter) = limiter(0, 10);
        assert!(!limiter.try_acquire("a"));
        clock.advance_millis(10_000);
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn zero_refill_never_refills() {
        let (clock, limiter) = limiter(2, 0);
        assert_eq!(drain(&limiter, "a"), 2);
        clock.advance_millis(u64::MAX / 2);
        assert!(!limiter.try_acquire("a"));
    }

    #[test]
    fn huge_elapsed_time_does_not_overflow() {
        let (clock, limiter) = limiter(u32::MAX, u32::MAX);
        assert!(limiter.try_acquire("a"));
        clock.advance_millis(u64::MAX - 1);
        assert!(limiter.try_acquire("a"));
    }

    /// A clock whose time can be set freely, including backwards.
    #[derive(Clone, Default)]
    struct SettableClock(Arc<std::sync::atomic::AtomicU64>);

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

        clock.0.store(5_000, Ordering::SeqCst);
        assert!(!limiter.try_acquire("a"));
        // Back at the original time: the 5 s "gap" must not count as refill.
        clock.0.store(10_000, Ordering::SeqCst);
        assert!(!limiter.try_acquire("a"));
        clock.0.store(11_000, Ordering::SeqCst);
        assert!(limiter.try_acquire("a"));
    }

    #[test]
    fn idle_full_buckets_are_reclaimed_without_changing_behavior() {
        let (clock, limiter) = limiter(2, 1);
        let keys: Vec<String> = (0..MIN_SWEEP_LEN * SHARD_COUNT * 4)
            .map(|i| format!("key-{i}"))
            .collect();
        for key in &keys {
            assert!(limiter.try_acquire(key));
        }
        // A still-depleted key must keep its state through sweeps.
        assert_eq!(drain(&limiter, "hot"), 2);

        clock.advance_millis(2000); // every bucket is full again
        for key in &keys {
            assert!(limiter.try_acquire(key));
        }
        let stored: usize = limiter
            .inner
            .shards
            .iter()
            .map(|s| s.lock().unwrap().buckets.len())
            .sum();
        assert!(stored < keys.len() * 2, "stored {stored} buckets");

        // Depleted again; reclamation must not hand out extra tokens.
        assert_eq!(drain(&limiter, "key-0"), 1);
    }

    #[test]
    fn sweep_keeps_depleted_buckets() {
        let (_, limiter) = limiter(1, 0);
        let keys: Vec<String> = (0..MIN_SWEEP_LEN * SHARD_COUNT * 2)
            .map(|i| format!("key-{i}"))
            .collect();
        for key in &keys {
            assert!(limiter.try_acquire(key));
        }
        for key in &keys {
            assert!(!limiter.try_acquire(key), "{key} was granted twice");
        }
    }

    #[test]
    fn is_send_sync_and_clones_share_state() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<RateLimiter<ManualClock>>();
        assert_send_sync::<RateLimiter<SystemClock>>();

        let (_, limiter) = limiter(1, 1);
        let other = limiter.clone();
        assert!(limiter.try_acquire("a"));
        assert!(!other.try_acquire("a"));
    }

    #[test]
    fn concurrent_acquires_never_exceed_capacity() {
        const CAPACITY: u32 = 1000;
        let (_, limiter) = limiter(CAPACITY, 0);
        let granted = AtomicUsize::new(0);
        thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for _ in 0..500 {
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
    fn concurrent_use_with_advancing_clock() {
        let (clock, limiter) = limiter(10, 1000);
        let granted = AtomicUsize::new(0);
        thread::scope(|s| {
            for t in 0..4 {
                let limiter = limiter.clone();
                let granted = &granted;
                s.spawn(move || {
                    for i in 0..1000 {
                        if limiter.try_acquire(&format!("k{}", (t + i) % 3)) {
                            granted.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                });
            }
            s.spawn(|| {
                for _ in 0..100 {
                    clock.advance_millis(1);
                    thread::yield_now();
                }
            });
        });
        // Upper bound: initial capacity + full refill over 100 ms, per key.
        assert!(granted.load(Ordering::Relaxed) <= 3 * (10 + 100));
    }

    #[test]
    fn debug_does_not_leak_keys() {
        let (_, limiter) = limiter(3, 1);
        assert!(limiter.try_acquire("secret-api-token"));
        let debug = format!("{limiter:?}");
        assert!(!debug.contains("secret-api-token"));
        assert!(debug.contains("capacity: 3"));
    }
}
