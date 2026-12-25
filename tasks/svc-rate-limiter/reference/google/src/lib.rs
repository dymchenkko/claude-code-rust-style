//! Per-key rate limiting.
//!
//! Reference solution following the Google Rust style guide.

pub mod clock;

use std::collections::HashMap;
use std::sync::Mutex;

use clock::Clock;

/// A token-bucket rate limiter keyed by string. Share it by reference.
#[derive(Debug)]
pub struct RateLimiter<C> {
    clock: C,
    capacity: u32,
    refill_per_second: u32,
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl<C: Clock> RateLimiter<C> {
    /// Creates a limiter where each key holds up to `capacity` tokens.
    pub fn new(clock: C, capacity: u32, refill_per_second: u32) -> Self {
        Self { clock, capacity, refill_per_second, buckets: Mutex::new(HashMap::new()) }
    }

    /// Takes one token for `key`; returns `false` if none is available.
    pub fn try_acquire(&self, key: &str) -> bool {
        let now = self.clock.now_millis();
        let mut buckets = self.buckets.lock().expect("bucket lock poisoned");
        acquire(&mut buckets, key, now, self.capacity, self.refill_per_second)
    }
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    /// Tokens scaled by 1000 so refill can be tracked in whole numbers.
    milli_tokens: u64,
    last_refill_millis: u64,
}

fn acquire(buckets: &mut HashMap<String, Bucket>, key: &str, now: u64, capacity: u32, refill_per_second: u32) -> bool {
    let max = u64::from(capacity) * 1_000;
    let bucket = buckets
        .entry(key.to_string())
        .or_insert(Bucket { milli_tokens: max, last_refill_millis: now });
    let elapsed = now.saturating_sub(bucket.last_refill_millis);
    bucket.milli_tokens = (bucket.milli_tokens + elapsed * u64::from(refill_per_second)).min(max);
    bucket.last_refill_millis = now;
    if bucket.milli_tokens >= 1_000 {
        bucket.milli_tokens -= 1_000;
        true
    } else {
        false
    }
}
