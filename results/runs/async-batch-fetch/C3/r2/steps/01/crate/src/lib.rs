//! Fetch many URLs concurrently.
//!
//! Implement [`fetcher::Fetcher`] for your HTTP client (or a fake in tests),
//! then call [`fetch_all`] to download a batch of URLs with bounded
//! concurrency, a per-attempt timeout, and retries. Results come back in input
//! order; URLs that never succeed yield a [`BatchError`].

mod batch;
pub mod fetcher;

#[doc(inline)]
pub use batch::{BatchError, fetch_all};
