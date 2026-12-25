//! Fetch many URLs concurrently.

mod batch;
pub mod fetcher;

pub use batch::{FailureCause, FetchFailure, FetchResult, fetch_all};
