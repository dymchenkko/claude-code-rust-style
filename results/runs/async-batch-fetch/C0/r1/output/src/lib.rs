//! Fetch many URLs concurrently.

pub mod batch;
pub mod fetcher;

pub use batch::{FailureKind, FetchFailure, fetch_all};
pub use fetcher::{FetchError, FetchFuture, FetchOptions, Fetcher};
