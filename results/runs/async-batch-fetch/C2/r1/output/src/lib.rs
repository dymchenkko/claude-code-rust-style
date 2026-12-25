//! Fetch many URLs concurrently.
//!
//! Applications implement [`Fetcher`] for their transport (an HTTP client in
//! production, a fake in tests) and call [`fetch_all`] to download a batch of
//! URLs with bounded concurrency, per-attempt timeouts, and retries.

pub mod fetcher;

mod batch;

pub use batch::{BatchFetchError, fetch_all};
pub use fetcher::{FetchError, FetchFuture, FetchOptions, Fetcher};
