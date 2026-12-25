//! Per-key rate limiting.
//!
//! [`RateLimiter`] caps how often each client key (for example an API token)
//! may perform an action, using one token bucket per key. Time is supplied by a
//! [`Clock`](clock::Clock), so production code can use
//! [`SystemClock`](clock::SystemClock) and tests can use
//! [`ManualClock`](clock::ManualClock).

#[expect(
    clippy::cast_possible_truncation,
    clippy::must_use_candidate,
    reason = "provided file, must not be modified"
)]
pub mod clock;
mod limiter;

pub use limiter::RateLimiter;
