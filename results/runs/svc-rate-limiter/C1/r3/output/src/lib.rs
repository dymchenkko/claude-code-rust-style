//! Per-key rate limiting.

pub mod clock;
mod limiter;

pub use limiter::RateLimiter;
