//! Concurrent, retrying batch fetches on top of [`Fetcher`].

use std::backtrace::Backtrace;
use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;
use std::time::Duration;

use crate::fetcher::{FetchError, FetchOptions, Fetcher};

/// Fetches every URL in `urls` with `fetcher`, returning one result per URL in input order.
///
/// URLs are processed by at most `options.concurrency` concurrent workers (a value of `0`
/// is treated as `1`). Each attempt is bounded by `options.timeout`; an attempt that fails
/// or times out is retried up to `options.retries` more times. Retries are issued
/// immediately, without backoff.
///
/// All work happens inside the returned future; nothing is spawned onto the runtime, so
/// `fetcher` and `urls` only need to be borrowed. Dropping the future cancels any
/// in-flight fetches.
///
/// # Examples
///
/// ```
/// use batchfetch::fetch_all;
/// use batchfetch::fetcher::{FetchError, FetchFuture, FetchOptions, Fetcher};
/// use std::time::Duration;
///
/// struct Echo;
///
/// impl Fetcher for Echo {
///     fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
///         Box::pin(async move {
///             if url.starts_with("bad") {
///                 Err(FetchError { message: "not found".into() })
///             } else {
///                 Ok(format!("body of {url}"))
///             }
///         })
///     }
/// }
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() {
/// let options = FetchOptions { concurrency: 4, retries: 2, timeout: Duration::from_secs(5) };
/// let results = fetch_all(&Echo, &["a", "bad"], options).await;
///
/// assert_eq!(results[0].as_deref().ok(), Some("body of a"));
/// let err = results[1].as_ref().unwrap_err();
/// assert!(err.is_fetch());
/// assert_eq!(err.attempts(), 3);
/// # }
/// ```
///
/// # Panics
///
/// Panics if polled outside a Tokio runtime with the time driver enabled, as required by
/// [`tokio::time::timeout`].
pub async fn fetch_all<F>(
    fetcher: &F,
    urls: &[&str],
    options: FetchOptions,
) -> Vec<Result<String, Error>>
where
    F: Fetcher + ?Sized,
{
    let workers = options.concurrency.max(1).min(urls.len());
    let next = AtomicUsize::new(0);

    let finished = join_all(
        (0..workers)
            .map(|_| worker(fetcher, urls, &next, &options))
            .collect(),
    )
    .await;

    let mut slots: Vec<Option<Result<String, Error>>> = (0..urls.len()).map(|_| None).collect();
    for (index, result) in finished.into_iter().flatten() {
        slots[index] = Some(result);
    }
    slots
        .into_iter()
        .enumerate()
        .map(|(index, slot)| slot.unwrap_or_else(|| panic!("no result produced for URL #{index}")))
        .collect()
}

/// Repeatedly claims the next unprocessed URL and fetches it, until none remain.
async fn worker<F>(
    fetcher: &F,
    urls: &[&str],
    next: &AtomicUsize,
    options: &FetchOptions,
) -> Vec<(usize, Result<String, Error>)>
where
    F: Fetcher + ?Sized,
{
    let mut done = Vec::new();
    loop {
        // Only used to hand out unique indices; no other memory is synchronized through it.
        let index = next.fetch_add(1, Ordering::Relaxed);
        let Some(url) = urls.get(index) else {
            return done;
        };
        done.push((index, fetch_one(fetcher, url, options).await));
    }
}

/// Fetches a single URL, retrying failed or timed-out attempts.
async fn fetch_one<F>(fetcher: &F, url: &str, options: &FetchOptions) -> Result<String, Error>
where
    F: Fetcher + ?Sized,
{
    let max_attempts = options.retries.saturating_add(1);
    let mut attempts = 0;
    loop {
        attempts += 1;
        let kind = match tokio::time::timeout(options.timeout, fetcher.fetch(url)).await {
            Ok(Ok(body)) => return Ok(body),
            Ok(Err(error)) => ErrorKind::Fetch(error),
            Err(_elapsed) => ErrorKind::Timeout(options.timeout),
        };
        if attempts >= max_attempts {
            return Err(Error::new(kind, url, attempts));
        }
    }
}

/// Drives all `futures` concurrently and returns their outputs in order.
async fn join_all<Fut: Future>(futures: Vec<Fut>) -> Vec<Fut::Output> {
    let mut futures: Vec<Pin<Box<Fut>>> = futures.into_iter().map(Box::pin).collect();
    let mut outputs: Vec<Option<Fut::Output>> = futures.iter().map(|_| None).collect();

    poll_fn(|cx| {
        let mut pending = false;
        for (future, output) in futures.iter_mut().zip(outputs.iter_mut()) {
            if output.is_none() {
                match future.as_mut().poll(cx) {
                    Poll::Ready(value) => *output = Some(value),
                    Poll::Pending => pending = true,
                }
            }
        }
        if pending {
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await;

    outputs
        .into_iter()
        .map(|output| output.expect("join_all only completes once every future is ready"))
        .collect()
}

#[derive(Debug)]
enum ErrorKind {
    Timeout(Duration),
    Fetch(FetchError),
}

/// A URL that could not be fetched within its allowed attempts.
///
/// Describes the outcome of the final attempt: either it exceeded the time limit
/// ([`is_timeout`](Self::is_timeout)) or the fetcher reported an error
/// ([`is_fetch`](Self::is_fetch)).
#[derive(Debug)]
pub struct Error {
    kind: ErrorKind,
    url: String,
    attempts: u32,
    backtrace: Backtrace,
}

impl Error {
    fn new(kind: ErrorKind, url: &str, attempts: u32) -> Self {
        Self {
            kind,
            url: url.to_owned(),
            attempts,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the final attempt timed out.
    #[must_use]
    pub fn is_timeout(&self) -> bool {
        matches!(self.kind, ErrorKind::Timeout(_))
    }

    /// Returns `true` if the final attempt failed with an error from the fetcher.
    #[must_use]
    pub fn is_fetch(&self) -> bool {
        matches!(self.kind, ErrorKind::Fetch(_))
    }

    /// Returns the fetcher's error if the final attempt failed with one.
    #[must_use]
    pub fn fetch_error(&self) -> Option<&FetchError> {
        match &self.kind {
            ErrorKind::Fetch(error) => Some(error),
            ErrorKind::Timeout(_) => None,
        }
    }

    /// Returns the total number of attempts made, including the first.
    #[must_use]
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// Returns the URL that failed.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let attempts = self.attempts;
        let url = &self.url;
        match &self.kind {
            ErrorKind::Timeout(limit) => write!(
                f,
                "fetching {url} failed after {attempts} attempt(s): last attempt timed out after {limit:?}"
            )?,
            ErrorKind::Fetch(error) => write!(
                f,
                "fetching {url} failed after {attempts} attempt(s): {error}"
            )?,
        }
        if let std::backtrace::BacktraceStatus::Captured = self.backtrace.status() {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.fetch_error().map(|error| error as _)
    }
}
