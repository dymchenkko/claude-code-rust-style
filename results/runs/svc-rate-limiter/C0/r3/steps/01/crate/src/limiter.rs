//! A thread-safe, per-key token-bucket rate limiter.

use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::sync::{Mutex, MutexGuard};

use crate::clock::Clock;

/// Token amounts are stored in thousandths of a token. Because the clock has millisecond
/// resolution, refilling `r` tokens per second is exactly `r` milli-tokens per millisecond, so
/// fractional refill accumulates with no rounding error.
const MILLI: u64 = 1_000;

/// Number of independently locked shards. Requests for different keys usually hit different
/// shards, so the HTTP threads and the scheduler rarely contend on the same lock.
const SHARDS: usize = 16;

#[derive(Debug)]
struct Bucket {
    /// Available tokens, in milli-tokens.
    tokens: u64,
    /// Clock reading (ms) up to which refill has been credited.
    last_refill: u64,
}

/// Limits how often each key may perform an action, using one token bucket per key.
///
/// Every key starts with a full bucket of `capacity` tokens; each bucket regains
/// `refill_per_second` tokens per second, never exceeding `capacity`.
///
/// `RateLimiter` is `Send + Sync`: create it once and share it (for example in an `Arc`)
/// between threads. All methods take `&self`.
pub struct RateLimiter<C: Clock> {
    clock: C,
    capacity_milli: u64,
    refill_per_second: u64,
    hasher: RandomState,
    shards: Box<[Mutex<HashMap<String, Bucket>>]>,
}

impl<C: Clock> RateLimiter<C> {
    /// Creates a limiter where each key may burst up to `capacity` actions and regains
    /// `refill_per_second` tokens per second.
    ///
    /// A `capacity` of 0 denies every request.
    pub fn new(clock: C, capacity: u32, refill_per_second: u32) -> Self {
        Self {
            clock,
            capacity_milli: u64::from(capacity) * MILLI,
            refill_per_second: u64::from(refill_per_second),
            hasher: RandomState::new(),
            shards: (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect(),
        }
    }

    /// Takes one token from `key`'s bucket and returns `true`, or returns `false` (taking
    /// nothing) if the bucket has less than one whole token.
    pub fn try_acquire(&self, key: &str) -> bool {
        let mut shard = self.shard(key);
        // Read the clock while holding the shard lock so that, for a given key, the
        // timestamps observed are applied in the order they were read.
        let now = self.clock.now_millis();

        let bucket = match shard.get_mut(key) {
            Some(bucket) => bucket,
            None => shard.entry(key.to_owned()).or_insert(Bucket {
                tokens: self.capacity_milli,
                last_refill: now,
            }),
        };

        self.refill(bucket, now);

        if bucket.tokens >= MILLI {
            bucket.tokens -= MILLI;
            true
        } else {
            false
        }
    }

    fn refill(&self, bucket: &mut Bucket, now: u64) {
        // A wall clock can step backwards. Treat that as "no time passed" and keep the later
        // timestamp, so the interval isn't credited twice once the clock catches up.
        if now <= bucket.last_refill {
            return;
        }
        let elapsed = now - bucket.last_refill;
        let added = elapsed.saturating_mul(self.refill_per_second);
        bucket.tokens = bucket.tokens.saturating_add(added).min(self.capacity_milli);
        bucket.last_refill = now;
    }

    fn shard(&self, key: &str) -> MutexGuard<'_, HashMap<String, Bucket>> {
        let index = (self.hasher.hash_one(key) as usize) % self.shards.len();
        // A panic while holding the lock can't leave a bucket half-updated (every mutation
        // is a plain field store), so recovering from poisoning is safe.
        self.shards[index]
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl<C: Clock + std::fmt::Debug> std::fmt::Debug for RateLimiter<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RateLimiter")
            .field("clock", &self.clock)
            .field("capacity", &(self.capacity_milli / MILLI))
            .field("refill_per_second", &self.refill_per_second)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{ManualClock, SystemClock};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use std::thread;

    fn limiter(capacity: u32, refill: u32) -> (ManualClock, RateLimiter<ManualClock>) {
        let clock = ManualClock::new();
        (clock.clone(), RateLimiter::new(clock, capacity, refill))
    }

    fn drain(limiter: &RateLimiter<impl Clock>, key: &str) -> usize {
        std::iter::from_fn(|| limiter.try_acquire(key).then_some(())).count()
    }

    #[test]
    fn new_key_starts_full() {
        let (_, rl) = limiter(5, 1);
        assert_eq!(drain(&rl, "a"), 5);
        assert!(!rl.try_acquire("a"));
    }

    #[test]
    fn keys_are_independent() {
        let (_, rl) = limiter(2, 1);
        assert_eq!(drain(&rl, "a"), 2);
        assert!(rl.try_acquire("b"));
        assert!(rl.try_acquire("b"));
        assert!(!rl.try_acquire("b"));
    }

    #[test]
    fn refills_over_time() {
        let (clock, rl) = limiter(3, 2);
        assert_eq!(drain(&rl, "a"), 3);
        clock.advance_millis(499);
        assert!(!rl.try_acquire("a"));
        clock.advance_millis(1);
        assert!(rl.try_acquire("a"));
        assert!(!rl.try_acquire("a"));
        clock.advance_millis(1_000);
        assert_eq!(drain(&rl, "a"), 2);
    }

    #[test]
    fn fractional_refill_accumulates() {
        // 1 token/s checked every 100 ms: the token appears after exactly 10 steps.
        let (clock, rl) = limiter(1, 1);
        assert!(rl.try_acquire("a"));
        for _ in 0..9 {
            clock.advance_millis(100);
            assert!(!rl.try_acquire("a"));
        }
        clock.advance_millis(100);
        assert!(rl.try_acquire("a"));
    }

    #[test]
    fn fractional_refill_accumulates_with_one_ms_steps() {
        let (clock, rl) = limiter(1, 3);
        assert!(rl.try_acquire("a"));
        // 3 tokens/s => one token every 333.33 ms; must be ready at 334 ms, not before 333.
        for _ in 0..333 {
            clock.advance_millis(1);
            assert!(!rl.try_acquire("a"));
        }
        clock.advance_millis(1);
        assert!(rl.try_acquire("a"));
    }

    #[test]
    fn refill_never_exceeds_capacity() {
        let (clock, rl) = limiter(4, 10);
        assert!(rl.try_acquire("a"));
        clock.advance_millis(3_600_000);
        assert_eq!(drain(&rl, "a"), 4);
    }

    #[test]
    fn failed_acquire_takes_nothing() {
        let (clock, rl) = limiter(1, 1);
        assert!(rl.try_acquire("a"));
        clock.advance_millis(500);
        for _ in 0..100 {
            assert!(!rl.try_acquire("a"));
        }
        clock.advance_millis(500);
        assert!(rl.try_acquire("a"));
    }

    #[test]
    fn zero_refill_never_recovers() {
        let (clock, rl) = limiter(2, 0);
        assert_eq!(drain(&rl, "a"), 2);
        clock.advance_millis(u64::MAX / 2);
        assert!(!rl.try_acquire("a"));
    }

    #[test]
    fn zero_capacity_denies_everything() {
        let (clock, rl) = limiter(0, 100);
        assert!(!rl.try_acquire("a"));
        clock.advance_millis(10_000);
        assert!(!rl.try_acquire("a"));
    }

    #[test]
    fn huge_values_do_not_overflow() {
        let (clock, rl) = limiter(u32::MAX, u32::MAX);
        assert!(rl.try_acquire("a"));
        clock.advance_millis(u64::MAX - 1);
        assert!(rl.try_acquire("a"));
    }

    #[test]
    fn new_key_created_late_starts_full_and_refills_from_creation() {
        let (clock, rl) = limiter(1, 1);
        clock.advance_millis(1_000_000);
        assert!(rl.try_acquire("late"));
        clock.advance_millis(999);
        assert!(!rl.try_acquire("late"));
        clock.advance_millis(1);
        assert!(rl.try_acquire("late"));
    }

    /// A clock whose time can be set to anything, including backwards.
    #[derive(Clone, Default)]
    struct SettableClock(Arc<AtomicU64>);
    impl Clock for SettableClock {
        fn now_millis(&self) -> u64 {
            self.0.load(Ordering::SeqCst)
        }
    }

    #[test]
    fn clock_going_backwards_is_not_double_credited() {
        let clock = SettableClock::default();
        clock.0.store(10_000, Ordering::SeqCst);
        let rl = RateLimiter::new(clock.clone(), 1, 1);
        assert!(rl.try_acquire("a"));
        clock.0.store(5_000, Ordering::SeqCst); // step back 5 s
        assert!(!rl.try_acquire("a"));
        clock.0.store(10_500, Ordering::SeqCst); // only 0.5 s after the last real reading
        assert!(!rl.try_acquire("a"));
        clock.0.store(11_000, Ordering::SeqCst);
        assert!(rl.try_acquire("a"));
    }

    #[test]
    fn works_with_system_clock() {
        let rl = RateLimiter::new(SystemClock, 3, 0);
        assert_eq!(drain(&rl, "a"), 3);
    }

    #[test]
    fn is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<RateLimiter<ManualClock>>();
        assert_send_sync::<RateLimiter<SystemClock>>();
    }

    #[test]
    fn concurrent_acquires_never_exceed_capacity() {
        let (_, rl) = limiter(1_000, 0);
        let rl = Arc::new(rl);
        let granted = Arc::new(AtomicUsize::new(0));
        let handles: Vec<_> = (0..16)
            .map(|_| {
                let rl = Arc::clone(&rl);
                let granted = Arc::clone(&granted);
                thread::spawn(move || {
                    for _ in 0..500 {
                        if rl.try_acquire("shared") {
                            granted.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(granted.load(Ordering::Relaxed), 1_000);
    }

    #[test]
    fn concurrent_acquires_with_refill_and_many_keys() {
        // HTTP-style workers hit many keys while a "scheduler" thread advances time and
        // uses its own key. Total grants per key must equal capacity + refill earned.
        let (clock, rl) = limiter(10, 10);
        let rl = Arc::new(rl);
        let keys: Vec<String> = (0..8).map(|i| format!("token-{i}")).collect();
        let counts: Arc<Vec<AtomicUsize>> =
            Arc::new((0..keys.len()).map(|_| AtomicUsize::new(0)).collect());

        let workers: Vec<_> = (0..8)
            .map(|_| {
                let rl = Arc::clone(&rl);
                let keys = keys.clone();
                let counts = Arc::clone(&counts);
                thread::spawn(move || {
                    for round in 0..2_000 {
                        let i = round % keys.len();
                        if rl.try_acquire(&keys[i]) {
                            counts[i].fetch_add(1, Ordering::Relaxed);
                        }
                    }
                })
            })
            .collect();

        let scheduler = {
            let rl = Arc::clone(&rl);
            let clock = clock.clone();
            thread::spawn(move || {
                let mut granted = 0;
                for _ in 0..100 {
                    clock.advance_millis(100);
                    if rl.try_acquire("scheduler") {
                        granted += 1;
                    }
                }
                granted
            })
        };

        for w in workers {
            w.join().unwrap();
        }
        assert_eq!(scheduler.join().unwrap(), 100);

        // Each key has had at most 10 s of refill (100 tokens) plus its initial 10.
        for c in counts.iter() {
            let n = c.load(Ordering::Relaxed);
            assert!((10..=110).contains(&n), "granted {n}");
        }
        // After everything settles, nothing more than the cap is ever available.
        clock.advance_millis(60_000);
        for key in &keys {
            assert_eq!(drain(&rl, key), 10);
        }
    }
}
