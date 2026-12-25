//! Fetch many URLs concurrently.

mod batch;
pub mod fetcher;

pub use batch::{FailureKind, FetchFailure, fetch_all};
pub use fetcher::{FetchError, FetchFuture, FetchOptions, Fetcher};
