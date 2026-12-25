//! Fetch many URLs concurrently.
//!
//! Implement [`fetcher::Fetcher`] for your HTTP client (or a fake in tests), then call
//! [`fetch_all`] to download a batch of URLs with bounded concurrency, a per-attempt
//! timeout, and retries. Results come back in input order; failures are reported as
//! [`Error`], which tells you whether the last attempt timed out or the fetcher failed,
//! and how many attempts were made.

mod batch;
pub mod fetcher;

#[doc(inline)]
pub use batch::{Error, fetch_all};
