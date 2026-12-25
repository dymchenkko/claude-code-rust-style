This crate is a library. Add a `RateLimiter` that limits how often each client key (for
example an API token) may perform an action, using a token bucket per key:

- `RateLimiter::new(clock, capacity: u32, refill_per_second: u32)`. Every key starts with a
  full bucket of `capacity` tokens, and each bucket regains `refill_per_second` tokens per
  second (fractional refill accumulates), never exceeding `capacity`.
- `try_acquire(&self, key) -> bool` takes one token from that key's bucket and returns
  `true`, or returns `false` and takes nothing if the bucket is empty. The key is a string.
- Time comes from the `Clock` trait in `src/clock.rs` (don't change that file). Tests use
  `ManualClock`, and production code will use a system clock.

In the application, the limiter is created once at startup and then used at the same time by
the HTTP middleware (on many threads) and by a background job scheduler. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
