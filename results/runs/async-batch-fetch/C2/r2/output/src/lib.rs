//! Fetch many URLs concurrently.
//!
//! Supply a [`Fetcher`](fetcher::Fetcher) implementation and call [`fetch_all`] to download
//! a batch of URLs with bounded concurrency, per-attempt timeouts, and retries.

mod batch;
pub mod fetcher;

pub use batch::{BatchFetchError, fetch_all};
