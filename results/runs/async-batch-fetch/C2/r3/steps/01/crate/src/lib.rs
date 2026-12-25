//! Fetch many URLs concurrently.
//!
//! Applications provide a [`Fetcher`] that downloads one URL; [`fetch_all`] drives it over a
//! batch of URLs with bounded concurrency, a per-attempt timeout, and retries.

mod batch;
pub mod fetcher;

pub use batch::{BatchFetchError, fetch_all};
pub use fetcher::{FetchError, FetchFuture, FetchOptions, Fetcher};
