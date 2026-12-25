//! Per-key rate limiting.
//!
//! [`RateLimiter`] keeps one token bucket per client key (for example an API
//! token) and decides whether that key may perform an action right now. Time
//! is read through the [`clock::Clock`] trait, so tests can drive it with
//! [`clock::ManualClock`] while production uses [`clock::SystemClock`].

pub mod clock;
mod limiter;

#[doc(inline)]
pub use limiter::RateLimiter;
