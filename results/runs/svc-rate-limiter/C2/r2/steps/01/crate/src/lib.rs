//! Per-key rate limiting.
//!
//! [`RateLimiter`] keeps one token bucket per client key (for example an API
//! token) and can be shared freely between threads. Time is supplied through
//! the [`Clock`](clock::Clock) trait, so production code can use
//! [`SystemClock`](clock::SystemClock) and tests can use
//! [`ManualClock`](clock::ManualClock).

pub mod clock;
mod limiter;

pub use limiter::RateLimiter;
