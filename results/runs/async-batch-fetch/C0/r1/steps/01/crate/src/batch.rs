//! Concurrent, bounded, retrying batch fetches.

use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;

use crate::fetcher::{FetchError, FetchOptions, Fetcher};

/// Why the final attempt for a URL failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureKind {
    /// The last attempt exceeded [`FetchOptions::timeout`].
    Timeout,
    /// The last attempt returned an error from the fetcher.
    Fetch(FetchError),
}

/// A URL that could not be fetched after all allowed attempts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchFailure {
    /// How the final attempt failed.
    pub kind: FailureKind,
    /// Total attempts made for this URL (first attempt plus retries).
    pub attempts: u32,
}

impl FetchFailure {
    /// Returns `true` if the final attempt timed out.
    pub fn is_timeout(&self) -> bool {
        matches!(self.kind, FailureKind::Timeout)
    }
}

impl fmt::Display for FetchFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            FailureKind::Timeout => write!(f, "timed out")?,
            FailureKind::Fetch(e) => write!(f, "{e}")?,
        }
        write!(f, " (after {} attempt(s))", self.attempts)
    }
}

impl std::error::Error for FetchFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            FailureKind::Timeout => None,
            FailureKind::Fetch(e) => Some(e),
        }
    }
}

/// Fetches every URL in `urls` and returns one result per URL, in input order.
///
/// * At most `options.concurrency` fetches run at once (a value of 0 is treated as 1).
/// * Each attempt is limited to `options.timeout`.
/// * A failed or timed-out attempt is retried up to `options.retries` more times;
///   retries happen immediately, without backoff.
///
/// Must be awaited inside a Tokio runtime with the time driver enabled.
/// The returned future is `Send` and does not spawn tasks, so `fetcher` and
/// `urls` need only outlive the call.
pub async fn fetch_all<F>(
    fetcher: &F,
    urls: &[&str],
    options: FetchOptions,
) -> Vec<Result<String, FetchFailure>>
where
    F: Fetcher + ?Sized,
{
    if urls.is_empty() {
        return Vec::new();
    }

    let workers = options.concurrency.max(1).min(urls.len());
    let next = AtomicUsize::new(0);

    // Each worker repeatedly claims the next unfetched URL, so at most
    // `workers` fetches are ever in flight.
    let worker = || async {
        let mut done = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(url) = urls.get(i) else { break };
            done.push((i, fetch_one(fetcher, url, &options).await));
        }
        done
    };

    let batches = join_all((0..workers).map(|_| worker()).collect()).await;

    let mut results: Vec<Option<Result<String, FetchFailure>>> =
        (0..urls.len()).map(|_| None).collect();
    for (i, r) in batches.into_iter().flatten() {
        results[i] = Some(r);
    }
    results
        .into_iter()
        .map(|r| r.expect("every URL is claimed by exactly one worker"))
        .collect()
}

async fn fetch_one<F>(
    fetcher: &F,
    url: &str,
    options: &FetchOptions,
) -> Result<String, FetchFailure>
where
    F: Fetcher + ?Sized,
{
    let max_attempts = options.retries.saturating_add(1);
    let mut attempts = 0;
    loop {
        attempts += 1;
        let kind = match tokio::time::timeout(options.timeout, fetcher.fetch(url)).await {
            Ok(Ok(body)) => return Ok(body),
            Ok(Err(e)) => FailureKind::Fetch(e),
            Err(_elapsed) => FailureKind::Timeout,
        };
        if attempts >= max_attempts {
            return Err(FetchFailure { kind, attempts });
        }
    }
}

/// Polls all futures concurrently on the current task and collects their outputs in order.
async fn join_all<Fut: Future>(futs: Vec<Fut>) -> Vec<Fut::Output> {
    let mut futs: Vec<Pin<Box<Fut>>> = futs.into_iter().map(Box::pin).collect();
    let mut outputs: Vec<Option<Fut::Output>> = futs.iter().map(|_| None).collect();
    let mut remaining = futs.len();
    poll_fn(|cx| {
        for (fut, out) in futs.iter_mut().zip(outputs.iter_mut()) {
            if out.is_none()
                && let Poll::Ready(v) = fut.as_mut().poll(cx)
            {
                *out = Some(v);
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
        .map(|o| o.expect("future completed"))
        .collect()
}
