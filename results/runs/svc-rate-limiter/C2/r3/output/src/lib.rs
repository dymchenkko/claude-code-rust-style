//! Per-key rate limiting.
//!
//! The main type is [`RateLimiter`], a token-bucket limiter that tracks one bucket per
//! client key (for example an API token). It is cheap to clone and safe to share between
//! threads, so a single instance can be created at startup and handed to every component
//! that needs it.
//!
//! ```
//! use ratelimit::RateLimiter;
//! use ratelimit::clock::SystemClock;
//!
//! // Bursts of up to 10 requests, sustained rate of 2 requests per second.
//! let limiter = RateLimiter::new(SystemClock, 10, 2);
//!
//! if limiter.try_acquire("api-token-123") {
//!     // handle the request
//! } else {
//!     // reject with 429 Too Many Requests
//! }
//! ```

pub mod clock;

mod limiter;

pub use limiter::RateLimiter;
