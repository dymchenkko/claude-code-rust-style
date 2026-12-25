//! Fetch many URLs concurrently.
//!
//! Implement [`fetcher::Fetcher`] for your download mechanism (an HTTP client,
//! or a fake in tests), then call [`fetch_all`] to download a batch of URLs with
//! bounded concurrency, per-attempt timeouts, and retries. Results come back in
//! input order, one per URL; failures are reported as [`BatchError`].
//!
//! [`fetch_all`] relies on [`tokio::time`] for timeouts and must run inside a
//! Tokio runtime with the time driver enabled.

mod batch;
pub mod fetcher;

#[doc(inline)]
pub use batch::{BatchError, fetch_all};
