//! Concurrent, retrying batch fetches on top of a [`Fetcher`].

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;
use std::time::Duration;

use crate::fetcher::{FetchError, FetchOptions, Fetcher};

/// Fetches every URL in `urls`, returning one result per URL in input order.
///
/// Up to `options.concurrency` fetches run at once; a value of `0` is treated
/// as `1`. Each attempt is limited to `options.timeout`. An attempt that fails
/// or times out is retried immediately, up to `options.retries` extra times,
/// so every URL gets at most `options.retries + 1` attempts. A URL whose last
/// attempt also fails yields a [`BatchError`] describing that final failure.
///
/// All work happens inside the returned future; no tasks are spawned, so
/// `fetcher` only needs to outlive the call. Dropping the future cancels all
/// in-flight fetches.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use batchfetch::fetch_all;
/// use batchfetch::fetcher::{FetchFuture, FetchOptions, Fetcher};
///
/// struct Echo;
///
/// impl Fetcher for Echo {
///     fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
///         Box::pin(async move { Ok(format!("body of {url}")) })
///     }
/// }
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() {
/// let options = FetchOptions { concurrency: 4, retries: 2, timeout: Duration::from_secs(10) };
/// let results = fetch_all(&Echo, &["a", "b"], options).await;
///
/// assert_eq!(results[0].as_deref().unwrap(), "body of a");
/// assert_eq!(results[1].as_deref().unwrap(), "body of b");
/// # }
/// ```
///
/// # Panics
///
/// The returned future panics when polled outside a Tokio runtime with the
/// time driver enabled, because per-attempt timeouts rely on Tokio timers.
pub async fn fetch_all<F>(
    fetcher: &F,
    urls: &[&str],
    options: FetchOptions,
) -> Vec<Result<String, BatchError>>
where
    F: Fetcher + ?Sized,
{
    let workers = options.concurrency.max(1).min(urls.len());
    let next = AtomicUsize::new(0);

    // A fixed pool of workers pulls URL indices from a shared counter. This
    // bounds in-flight fetches to `workers` without allocating one future per
    // URL up front.
    let pool: Vec<_> = (0..workers)
        .map(|_| worker(fetcher, urls, options, &next))
        .collect();
    let finished = join_all(pool).await;

    let mut results: Vec<Option<Result<String, BatchError>>> =
        std::iter::repeat_with(|| None).take(urls.len()).collect();
    for (index, result) in finished.into_iter().flatten() {
        results[index] = Some(result);
    }
    results
        .into_iter()
        .map(|r| r.expect("every URL index is claimed by exactly one worker"))
        .collect()
}

/// Processes URLs claimed from `next` until none remain.
async fn worker<F>(
    fetcher: &F,
    urls: &[&str],
    options: FetchOptions,
    next: &AtomicUsize,
) -> Vec<(usize, Result<String, BatchError>)>
where
    F: Fetcher + ?Sized,
{
    let mut done = Vec::new();
    loop {
        // Relaxed suffices: the counter only hands out unique indices, it
        // does not publish any other data.
        let index = next.fetch_add(1, Ordering::Relaxed);
        let Some(url) = urls.get(index) else {
            return done;
        };
        done.push((index, fetch_with_retries(fetcher, url, options).await));
    }
}

/// Fetches one URL, retrying failed or timed-out attempts.
async fn fetch_with_retries<F>(
    fetcher: &F,
    url: &str,
    options: FetchOptions,
) -> Result<String, BatchError>
where
    F: Fetcher + ?Sized,
{
    let max_attempts = options.retries.saturating_add(1);
    let mut attempts = 0;
    loop {
        attempts += 1;
        let cause = match tokio::time::timeout(options.timeout, fetcher.fetch(url)).await {
            Ok(Ok(body)) => return Ok(body),
            Ok(Err(error)) => Cause::Fetch(error),
            Err(_elapsed) => Cause::Timeout(options.timeout),
        };
        if attempts >= max_attempts {
            return Err(BatchError::new(url, attempts, cause));
        }
    }
}

/// Drives all `futures` concurrently and returns their outputs in order.
async fn join_all<Fut: Future>(futures: Vec<Fut>) -> Vec<Fut::Output> {
    let mut pending: Vec<Pin<Box<Fut>>> = futures.into_iter().map(Box::pin).collect();
    let mut outputs: Vec<Option<Fut::Output>> = std::iter::repeat_with(|| None)
        .take(pending.len())
        .collect();
    let mut remaining = pending.len();

    poll_fn(|cx| {
        for (future, output) in pending.iter_mut().zip(outputs.iter_mut()) {
            if output.is_none()
                && let Poll::Ready(value) = future.as_mut().poll(cx)
            {
                *output = Some(value);
                remaining -= 1;
            }
        }
        if remaining == 0 {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;

    outputs
        .into_iter()
        .map(|o| o.expect("join_all completes only after every future is ready"))
        .collect()
}

/// Why the final attempt for a URL failed.
#[derive(Debug)]
enum Cause {
    Timeout(Duration),
    Fetch(FetchError),
}

/// A URL that could not be fetched within its allowed attempts.
///
/// Describes the final attempt: whether it timed out or the fetcher returned
/// an error, and how many attempts were made in total.
#[derive(Debug)]
pub struct BatchError {
    url: String,
    attempts: u32,
    cause: Cause,
    backtrace: Backtrace,
}

impl BatchError {
    fn new(url: &str, attempts: u32, cause: Cause) -> Self {
        Self {
            url: url.to_owned(),
            attempts,
            cause,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the URL that failed.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Returns how many attempts were made, including the first.
    #[must_use]
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// Returns `true` if the final attempt exceeded the per-attempt timeout.
    #[must_use]
    pub fn is_timeout(&self) -> bool {
        matches!(self.cause, Cause::Timeout(_))
    }

    /// Returns `true` if the final attempt failed with an error from the fetcher.
    #[must_use]
    pub fn is_fetch(&self) -> bool {
        matches!(self.cause, Cause::Fetch(_))
    }

    /// Returns the fetcher's error if the final attempt failed with one.
    #[must_use]
    pub fn fetch_error(&self) -> Option<&FetchError> {
        match &self.cause {
            Cause::Fetch(error) => Some(error),
            Cause::Timeout(_) => None,
        }
    }
}

impl fmt::Display for BatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let attempts = self.attempts;
        let plural = if attempts == 1 { "" } else { "s" };
        write!(
            f,
            "giving up on {} after {attempts} attempt{plural}: ",
            self.url
        )?;
        match &self.cause {
            Cause::Timeout(limit) => write!(f, "last attempt timed out after {limit:?}")?,
            Cause::Fetch(error) => write!(f, "{error}")?,
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for BatchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.fetch_error().map(|e| e as _)
    }
}
