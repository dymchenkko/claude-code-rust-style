//! Fetch many URLs concurrently.

pub mod fetcher;

use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;

pub use fetcher::{FetchError, FetchFuture, FetchOptions, Fetcher};

/// Why the last attempt for a URL failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttemptError {
    /// The attempt did not finish within [`FetchOptions::timeout`].
    Timeout,
    /// The fetcher returned an error.
    Fetch(FetchError),
}

impl fmt::Display for AttemptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AttemptError::Timeout => f.write_str("timed out"),
            AttemptError::Fetch(e) => e.fmt(f),
        }
    }
}

/// A URL that failed on every attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchFailure {
    /// How many attempts were made (the first one plus retries).
    pub attempts: u64,
    /// Why the final attempt failed.
    pub last_error: AttemptError,
}

impl FetchFailure {
    /// Whether the final attempt timed out.
    pub fn is_timeout(&self) -> bool {
        matches!(self.last_error, AttemptError::Timeout)
    }
}

impl fmt::Display for FetchFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = if self.attempts == 1 { "" } else { "s" };
        write!(f, "{} after {} attempt{s}", self.last_error, self.attempts)
    }
}

impl std::error::Error for FetchFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.last_error {
            AttemptError::Timeout => None,
            AttemptError::Fetch(e) => Some(e),
        }
    }
}

/// Fetches every URL in `urls` and returns one result per URL, in input order.
///
/// * At most `options.concurrency` attempts are in flight at once (a value of
///   0 is treated as 1).
/// * Each attempt is limited to `options.timeout`.
/// * A failed or timed-out attempt is retried immediately, up to
///   `options.retries` extra times per URL.
///
/// Must be awaited inside a Tokio runtime with the time driver enabled.
/// If the fetcher panics, the panic propagates to the caller.
pub async fn fetch_all<F>(
    fetcher: &F,
    urls: &[&str],
    options: FetchOptions,
) -> Vec<Result<String, FetchFailure>>
where
    F: Fetcher + ?Sized,
{
    let workers = options.concurrency.max(1).min(urls.len());
    let next = AtomicUsize::new(0);

    // A fixed pool of workers, each pulling the next unclaimed URL. Each
    // worker runs one attempt at a time, which bounds in-flight attempts.
    let mut pool: Vec<Option<Pin<Box<_>>>> = (0..workers)
        .map(|_| Some(Box::pin(worker(fetcher, urls, &options, &next))))
        .collect();
    let mut results: Vec<Option<Result<String, FetchFailure>>> = vec![None; urls.len()];

    poll_fn(|cx| {
        let mut pending = false;
        for slot in pool.iter_mut() {
            if let Some(fut) = slot {
                match fut.as_mut().poll(cx) {
                    Poll::Ready(done) => {
                        for (i, r) in done {
                            results[i] = Some(r);
                        }
                        *slot = None;
                    }
                    Poll::Pending => pending = true,
                }
            }
        }
        if pending { Poll::Pending } else { Poll::Ready(()) }
    })
    .await;

    results
        .into_iter()
        .map(|r| r.expect("every URL is claimed by exactly one worker"))
        .collect()
}

async fn worker<F>(
    fetcher: &F,
    urls: &[&str],
    options: &FetchOptions,
    next: &AtomicUsize,
) -> Vec<(usize, Result<String, FetchFailure>)>
where
    F: Fetcher + ?Sized,
{
    let mut out = Vec::new();
    loop {
        let i = next.fetch_add(1, Ordering::Relaxed);
        let Some(url) = urls.get(i) else { break };
        out.push((i, fetch_one(fetcher, url, options).await));
    }
    out
}

async fn fetch_one<F>(
    fetcher: &F,
    url: &str,
    options: &FetchOptions,
) -> Result<String, FetchFailure>
where
    F: Fetcher + ?Sized,
{
    let max_attempts = u64::from(options.retries) + 1;
    let mut attempts = 0;
    loop {
        attempts += 1;
        let last_error = match tokio::time::timeout(options.timeout, fetcher.fetch(url)).await {
            Ok(Ok(body)) => return Ok(body),
            Ok(Err(e)) => AttemptError::Fetch(e),
            Err(_) => AttemptError::Timeout,
        };
        if attempts >= max_attempts {
            return Err(FetchFailure { attempts, last_error });
        }
    }
}

#[cfg(test)]
mod tests;
