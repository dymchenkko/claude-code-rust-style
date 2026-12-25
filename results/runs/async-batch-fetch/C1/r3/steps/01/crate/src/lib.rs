//! Fetch many URLs concurrently.

mod batch;
pub mod fetcher;

pub use batch::{FailureKind, FetchFailure, FetchResult, fetch_all};
