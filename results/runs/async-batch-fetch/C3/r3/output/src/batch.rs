//! Concurrent, retrying batch fetches on top of [`Fetcher`].

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;

use crate::fetcher::{FetchError, FetchOptions, Fetcher};

/// Fetches every URL in `urls` with `fetcher`, returning one result per URL in input order.
///
/// Up to `options.concurrency` URLs are fetched at once; a value of `0` is
/// treated as `1`. Each attempt is bounded by `options.timeout`. An attempt that
/// fails or times out is retried immediately, up to `options.retries` extra
/// attempts per URL, so a URL is tried at most `options.retries + 1` times.
/// Retries of a URL occupy the same concurrency slot as its first attempt.
///
/// Failure of one URL never affects the others; the returned future always
/// resolves once every URL has either succeeded or exhausted its attempts.
///
/// The timeouts use [`tokio::time`], so the returned future must be polled
/// inside a Tokio runtime with the time driver enabled.
///
/// # Errors
///
/// Each element is `Err` with a [`BatchError`] if the URL failed on its final
/// attempt. [`BatchError::is_timeout`] and [`BatchError::is_fetch`] tell the two
/// failure kinds apart, and [`BatchError::attempts`] reports how many attempts
/// were made.
///
/// # Panics
///
/// Panics if polled outside a Tokio runtime with the time driver enabled.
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
/// let options = FetchOptions { concurrency: 4, retries: 2, timeout: Duration::from_secs(5) };
/// let results = fetch_all(&Echo, &["a", "b"], options).await;
///
/// assert_eq!(results[0].as_deref().unwrap(), "body of a");
/// assert_eq!(results[1].as_deref().unwrap(), "body of b");
/// # }
/// ```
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
    // bounds in-flight fetches by the pool size without spawning (which would
    // require `'static` borrows of `fetcher` and `urls`).
    let pool: Vec<_> = (0..workers)
        .map(|_| worker(fetcher, urls, options, &next))
        .collect();

    let mut slots: Vec<Option<Result<String, BatchError>>> = Vec::with_capacity(urls.len());
    slots.resize_with(urls.len(), || None);
    for (index, result) in join_all(pool).await.into_iter().flatten() {
        slots[index] = Some(result);
    }

    slots
        .into_iter()
        .map(|slot| slot.expect("every URL index is claimed by exactly one worker"))
        .collect()
}

/// Processes URLs until none are left, returning `(index, result)` pairs.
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
        let index = next.fetch_add(1, Ordering::Relaxed);
        let Some(url) = urls.get(index) else {
            return done;
        };
        done.push((index, fetch_one(fetcher, url, options).await));
    }
}

/// Fetches a single URL with per-attempt timeouts and retries.
async fn fetch_one<F>(fetcher: &F, url: &str, options: FetchOptions) -> Result<String, BatchError>
where
    F: Fetcher + ?Sized,
{
    let max_attempts = options.retries.saturating_add(1);
    let mut attempt = 0;
    loop {
        attempt += 1;
        let kind = match tokio::time::timeout(options.timeout, fetcher.fetch(url)).await {
            Ok(Ok(body)) => return Ok(body),
            Ok(Err(error)) => Kind::Fetch(error),
            Err(_elapsed) => Kind::Timeout,
        };
        if attempt >= max_attempts {
            return Err(BatchError::new(url, attempt, kind));
        }
    }
}

/// Polls all `futures` concurrently and returns their outputs in order.
async fn join_all<'a, T>(futures: Vec<impl Future<Output = T> + Send + 'a>) -> Vec<T> {
    let mut pending: Vec<Option<Pin<Box<dyn Future<Output = T> + Send + 'a>>>> = futures
        .into_iter()
        .map(|f| Some(Box::pin(f) as Pin<Box<dyn Future<Output = T> + Send + 'a>>))
        .collect();
    let mut outputs: Vec<Option<T>> = Vec::with_capacity(pending.len());
    outputs.resize_with(pending.len(), || None);
    let mut remaining = pending.len();

    poll_fn(|cx| {
        for (slot, output) in pending.iter_mut().zip(outputs.iter_mut()) {
            if let Some(future) = slot
                && let Poll::Ready(value) = future.as_mut().poll(cx)
            {
                *output = Some(value);
                *slot = None;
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
        .map(|o| o.expect("join_all resolves only after every future completed"))
        .collect()
}

#[derive(Debug)]
enum Kind {
    Timeout,
    Fetch(FetchError),
}

/// A URL that still failed after its final attempt in [`fetch_all`].
///
/// The failure reflects the last attempt only: use [`is_timeout`](Self::is_timeout)
/// or [`is_fetch`](Self::is_fetch) to tell whether it timed out or the fetcher
/// returned an error, and [`attempts`](Self::attempts) for the total number of
/// attempts made. The fetcher's error, if any, is available via
/// [`fetch_error`](Self::fetch_error) and [`std::error::Error::source`].
#[derive(Debug)]
pub struct BatchError {
    url: String,
    attempts: u32,
    kind: Kind,
    backtrace: Backtrace,
}

impl BatchError {
    fn new(url: &str, attempts: u32, kind: Kind) -> Self {
        Self {
            url: url.to_owned(),
            attempts,
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the URL that failed.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Returns how many attempts were made for this URL, including the first.
    #[must_use]
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// Returns `true` if the final attempt exceeded the per-attempt timeout.
    #[must_use]
    pub fn is_timeout(&self) -> bool {
        matches!(self.kind, Kind::Timeout)
    }

    /// Returns `true` if the final attempt failed with an error from the fetcher.
    #[must_use]
    pub fn is_fetch(&self) -> bool {
        matches!(self.kind, Kind::Fetch(_))
    }

    /// Returns the fetcher's error if the final attempt failed with one.
    #[must_use]
    pub fn fetch_error(&self) -> Option<&FetchError> {
        match &self.kind {
            Kind::Fetch(error) => Some(error),
            Kind::Timeout => None,
        }
    }
}

impl fmt::Display for BatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let plural = if self.attempts == 1 { "" } else { "s" };
        match &self.kind {
            Kind::Timeout => write!(
                f,
                "fetching {} timed out after {} attempt{plural}",
                self.url, self.attempts
            )?,
            Kind::Fetch(error) => write!(
                f,
                "fetching {} failed after {} attempt{plural}: {error}",
                self.url, self.attempts
            )?,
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
