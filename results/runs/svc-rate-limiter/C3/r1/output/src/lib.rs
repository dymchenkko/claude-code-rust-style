//! Per-key rate limiting with token buckets.
//!
//! The main entry point is [`RateLimiter`], which keeps one token bucket per
//! client key (for example an API token). Each key starts with a full bucket;
//! every permitted action takes one token, and tokens flow back in at a fixed
//! rate up to the bucket's capacity.
//!
//! Time is supplied through the [`clock::Clock`] trait, so production code can
//! use [`clock::SystemClock`] while tests drive time explicitly with
//! [`clock::ManualClock`].
//!
//! # Examples
//!
//! ```
//! use ratelimit::RateLimiter;
//! use ratelimit::clock::ManualClock;
//!
//! let clock = ManualClock::new();
//! // Bursts of up to 2 actions, then 1 action per second.
//! let limiter = RateLimiter::new(clock.clone(), 2, 1);
//!
//! assert!(limiter.try_acquire("token-a"));
//! assert!(limiter.try_acquire("token-a"));
//! assert!(!limiter.try_acquire("token-a"));
//! assert!(limiter.try_acquire("token-b")); // Keys are independent.
//!
//! clock.advance_millis(1_000);
//! assert!(limiter.try_acquire("token-a"));
//! ```

pub mod clock;
mod limiter;

#[doc(inline)]
pub use limiter::RateLimiter;
