//! Per-key rate limiting.
//!
//! [`RateLimiter`] keeps one token bucket per client key (for example an API
//! token). Each bucket starts full, refills continuously at a fixed rate, and
//! every permitted action consumes one token. Time is read from a
//! [`clock::Clock`], so tests can drive it with [`clock::ManualClock`] while
//! production uses [`clock::SystemClock`].
//!
//! A limiter is cheap to [`Clone`]; clones share the same buckets, so a single
//! instance created at startup can be handed to request handlers on many
//! threads and to background jobs at the same time.
//!
//! # Examples
//!
//! ```
//! use ratelimit::RateLimiter;
//! use ratelimit::clock::ManualClock;
//!
//! let clock = ManualClock::new();
//! let limiter = RateLimiter::new(clock.clone(), 2, 1);
//!
//! assert!(limiter.try_acquire("token-a"));
//! assert!(limiter.try_acquire("token-a"));
//! assert!(!limiter.try_acquire("token-a")); // bucket empty
//! assert!(limiter.try_acquire("token-b")); // other keys are independent
//!
//! clock.advance_millis(1_000);
//! assert!(limiter.try_acquire("token-a")); // one token refilled
//! ```

pub mod clock;
mod limiter;

#[doc(inline)]
pub use limiter::RateLimiter;
