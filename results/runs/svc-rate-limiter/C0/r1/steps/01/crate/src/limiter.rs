//! Token-bucket rate limiter keyed by string.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use crate::clock::Clock;

/// Tokens are tracked in thousandths so that fractional refill accumulates
/// exactly with integer math: at `r` tokens/second, one millisecond adds
/// exactly `r` milli-tokens.
const MILLI: u64 = 1000;

#[derive(Debug)]
struct Bucket {
    /// Available tokens, in milli-tokens.
    milli_tokens: u64,
    /// Clock reading at which `milli_tokens` was last brought up to date.
    last_refill_ms: u64,
}

/// Limits how often each key may perform an action, using one token bucket per key.
///
/// `RateLimiter` is `Send + Sync`; create it once and share it (e.g. in an
/// `Arc`) between request-handling threads and background jobs.
pub struct RateLimiter<C: Clock> {
    clock: C,
    capacity_milli: u64,
    refill_milli_per_ms: u64,
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl<C: Clock> RateLimiter<C> {
    /// Creates a limiter where every key starts with `capacity` tokens and
    /// regains `refill_per_second` tokens per second, up to `capacity`.
    pub fn new(clock: C, capacity: u32, refill_per_second: u32) -> Self {
        Self {
            clock,
            capacity_milli: u64::from(capacity) * MILLI,
            // r tokens/s == r * 1000 milli-tokens / 1000 ms == r milli-tokens/ms.
            refill_milli_per_ms: u64::from(refill_per_second),
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Takes one token from `key`'s bucket and returns `true`, or returns
    /// `false` (taking nothing) if the bucket has less than one token.
    pub fn try_acquire(&self, key: &str) -> bool {
        let mut buckets = self.lock();
        // Read the clock while holding the lock so that updates to a bucket
        // see non-decreasing timestamps (barring a clock that steps backwards).
        let now = self.clock.now_millis();

        let bucket = match buckets.get_mut(key) {
            Some(b) => {
                self.refill(b, now);
                b
            }
            None => buckets.entry(key.to_owned()).or_insert(Bucket {
                milli_tokens: self.capacity_milli,
                last_refill_ms: now,
            }),
        };

        if bucket.milli_tokens >= MILLI {
            bucket.milli_tokens -= MILLI;
            true
        } else {
            false
        }
    }

    fn refill(&self, bucket: &mut Bucket, now: u64) {
        // A wall clock can step backwards; treat that as no time passing and
        // keep the later timestamp so the step is not credited twice.
        let Some(elapsed) = now.checked_sub(bucket.last_refill_ms) else {
            return;
        };
        let gained = elapsed.saturating_mul(self.refill_milli_per_ms);
        bucket.milli_tokens = bucket.milli_tokens.saturating_add(gained).min(self.capacity_milli);
        bucket.last_refill_ms = now;
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Bucket>> {
        // Every critical section leaves the map consistent, so a panic in
        // another thread (e.g. in a user-supplied Clock) is safe to ignore.
        self.buckets.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    fn limiter(capacity: u32, rate: u32) -> (ManualClock, RateLimiter<ManualClock>) {
        let clock = ManualClock::new();
        (clock.clone(), RateLimiter::new(clock, capacity, rate))
    }

    fn drain(l: &RateLimiter<ManualClock>, key: &str) -> usize {
        std::iter::from_fn(|| l.try_acquire(key).then_some(())).count()
    }

    #[test]
    fn starts_full_then_empties() {
        let (_, l) = limiter(3, 1);
        assert!(l.try_acquire("a"));
        assert!(l.try_acquire("a"));
        assert!(l.try_acquire("a"));
        assert!(!l.try_acquire("a"));
        assert!(!l.try_acquire("a"));
    }

    #[test]
    fn keys_are_independent() {
        let (_, l) = limiter(2, 1);
        assert_eq!(drain(&l, "a"), 2);
        assert_eq!(drain(&l, "b"), 2);
        assert!(!l.try_acquire("a"));
    }

    #[test]
    fn refills_over_time() {
        let (clock, l) = limiter(5, 2);
        assert_eq!(drain(&l, "a"), 5);
        clock.advance_millis(1000);
        assert_eq!(drain(&l, "a"), 2);
    }

    #[test]
    fn fractional_refill_accumulates() {
        let (clock, l) = limiter(1, 1);
        assert!(l.try_acquire("a"));
        // Many small steps, each worth less than a token, with failed attempts between.
        for _ in 0..9 {
            clock.advance_millis(100);
            assert!(!l.try_acquire("a"));
        }
        clock.advance_millis(100);
        assert!(l.try_acquire("a"));
    }

    #[test]
    fn fractional_refill_with_uneven_rate() {
        // 3 tokens/s: one token every 333.33 ms.
        let (clock, l) = limiter(10, 3);
        assert_eq!(drain(&l, "a"), 10);
        clock.advance_millis(333);
        assert!(!l.try_acquire("a"));
        clock.advance_millis(1);
        assert!(l.try_acquire("a"));
        clock.advance_millis(666);
        assert_eq!(drain(&l, "a"), 2);
    }

    #[test]
    fn refill_never_exceeds_capacity() {
        let (clock, l) = limiter(4, 10);
        assert!(l.try_acquire("a"));
        clock.advance_millis(60_000);
        assert_eq!(drain(&l, "a"), 4);
    }

    #[test]
    fn huge_time_jump_does_not_overflow() {
        let (clock, l) = limiter(2, u32::MAX);
        assert_eq!(drain(&l, "a"), 2);
        clock.advance_millis(u64::MAX / 2);
        assert_eq!(drain(&l, "a"), 2);
    }

    #[test]
    fn zero_capacity_always_denies() {
        let (clock, l) = limiter(0, 5);
        assert!(!l.try_acquire("a"));
        clock.advance_millis(10_000);
        assert!(!l.try_acquire("a"));
    }

    #[test]
    fn zero_refill_never_refills() {
        let (clock, l) = limiter(2, 0);
        assert_eq!(drain(&l, "a"), 2);
        clock.advance_millis(1_000_000);
        assert!(!l.try_acquire("a"));
    }

    #[test]
    fn new_key_seen_late_starts_full() {
        let (clock, l) = limiter(3, 1);
        clock.advance_millis(5_000);
        assert_eq!(drain(&l, "late"), 3);
    }

    /// A clock that can step backwards, like a wall clock adjusted by NTP.
    struct SteppingClock(std::sync::atomic::AtomicU64);
    impl Clock for SteppingClock {
        fn now_millis(&self) -> u64 {
            self.0.load(Ordering::SeqCst)
        }
    }

    #[test]
    fn backwards_clock_step_grants_nothing_extra() {
        let clock = Arc::new(SteppingClock(10_000.into()));
        struct Shared(Arc<SteppingClock>);
        impl Clock for Shared {
            fn now_millis(&self) -> u64 {
                self.0.now_millis()
            }
        }
        let l = RateLimiter::new(Shared(clock.clone()), 2, 1);
        assert!(l.try_acquire("a"));
        assert!(l.try_acquire("a"));
        clock.0.store(5_000, Ordering::SeqCst); // step back 5s
        assert!(!l.try_acquire("a"));
        clock.0.store(9_000, Ordering::SeqCst); // still before last refill
        assert!(!l.try_acquire("a"));
        clock.0.store(11_000, Ordering::SeqCst); // 1s after last real refill
        assert!(l.try_acquire("a"));
        assert!(!l.try_acquire("a"));
    }

    #[test]
    fn is_send_and_sync() {
        fn check<T: Send + Sync>() {}
        check::<RateLimiter<ManualClock>>();
        check::<RateLimiter<crate::clock::SystemClock>>();
    }

    #[test]
    fn concurrent_acquires_never_exceed_capacity() {
        const CAPACITY: u32 = 1_000;
        let (_, l) = limiter(CAPACITY, 0);
        let l = Arc::new(l);
        let granted = Arc::new(AtomicUsize::new(0));

        let handles: Vec<_> = (0..16)
            .map(|_| {
                let (l, granted) = (l.clone(), granted.clone());
                thread::spawn(move || {
                    for _ in 0..500 {
                        if l.try_acquire("shared") {
                            granted.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(granted.load(Ordering::Relaxed), CAPACITY as usize);
    }

    #[test]
    fn concurrent_with_advancing_clock_grants_exact_total() {
        // Capacity is large enough that refill is never clipped, so every
        // token (initial + refilled) must be granted exactly once.
        let (clock, l) = limiter(1_000, 100);
        let l = Arc::new(l);
        let granted = Arc::new(AtomicUsize::new(0));

        let workers: Vec<_> = (0..8)
            .map(|_| {
                let (l, granted) = (l.clone(), granted.clone());
                thread::spawn(move || {
                    for _ in 0..200 {
                        if l.try_acquire("k") {
                            granted.fetch_add(1, Ordering::Relaxed);
                        }
                        thread::yield_now();
                    }
                })
            })
            .collect();
        let ticker = {
            let clock = clock.clone();
            thread::spawn(move || {
                for _ in 0..100 {
                    clock.advance_millis(10); // 1 token each, 1s total
                    thread::yield_now();
                }
            })
        };
        ticker.join().unwrap();
        for w in workers {
            w.join().unwrap();
        }
        // Collect anything refilled after the workers stopped.
        let leftover = drain(&l, "k");
        assert_eq!(granted.load(Ordering::Relaxed) + leftover, 1_000 + 100);
    }
}
