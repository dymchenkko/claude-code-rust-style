//! The fetcher abstraction (provided; do not modify).

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

/// A future returned by [`Fetcher::fetch`].
pub type FetchFuture<'a> = Pin<Box<dyn Future<Output = Result<String, FetchError>> + Send + 'a>>;

/// Downloads a single URL.
pub trait Fetcher: Send + Sync {
    /// Fetches `url` and returns the body.
    fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a>;
}

/// A failed fetch attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchError {
    /// What went wrong.
    pub message: String,
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "fetch failed: {}", self.message)
    }
}

impl std::error::Error for FetchError {}

/// Options for fetching a batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FetchOptions {
    /// Maximum fetches in flight at once.
    pub concurrency: usize,
    /// Extra attempts after the first failure.
    pub retries: u32,
    /// Time limit for each attempt.
    pub timeout: Duration,
}
