//! Fetch many URLs concurrently.

pub mod fetcher;

use std::fmt;

use fetcher::{FetchError, FetchOptions, Fetcher};
use tokio::sync::Semaphore;

/// How the last attempt for a URL failed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FailureKind {
    /// The attempt exceeded the timeout.
    Timeout,
    /// The fetcher returned an error.
    Fetch(FetchError),
}

/// A URL that could not be fetched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchFailure {
    attempts: u32,
    kind: FailureKind,
}

impl FetchFailure {
    /// Number of attempts made.
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// How the last attempt failed.
    pub fn kind(&self) -> &FailureKind {
        &self.kind
    }
}

impl fmt::Display for FetchFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            FailureKind::Timeout => write!(f, "timed out after {} attempts", self.attempts),
            FailureKind::Fetch(e) => write!(f, "{e} (after {} attempts)", self.attempts),
        }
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

async fn fetch_one<F: Fetcher + ?Sized>(fetcher: &F, url: &str, options: FetchOptions) -> Result<String, FetchFailure> {
    let mut attempts = 0;
    loop {
        attempts += 1;
        let kind = match tokio::time::timeout(options.timeout, fetcher.fetch(url)).await {
            Ok(Ok(body)) => return Ok(body),
            Ok(Err(e)) => FailureKind::Fetch(e),
            Err(_) => FailureKind::Timeout,
        };
        if attempts > options.retries {
            return Err(FetchFailure { attempts, kind });
        }
    }
}

/// Fetches every URL, at most `options.concurrency` at a time, returning results in input order.
pub async fn fetch_all<F: Fetcher + ?Sized>(
    fetcher: &F,
    urls: &[&str],
    options: FetchOptions,
) -> Vec<Result<String, FetchFailure>> {
    let permits = Semaphore::new(options.concurrency.max(1));
    let tasks = urls.iter().map(|url| async {
        let _permit = permits.acquire().await.expect("semaphore is never closed");
        fetch_one(fetcher, url, options).await
    });
    join_all(tasks).await
}

/// Minimal ordered join so the crate needs no extra dependency.
async fn join_all<Fut: std::future::Future>(futures: impl IntoIterator<Item = Fut>) -> Vec<Fut::Output> {
    use std::pin::Pin;
    use std::task::Poll;
    let mut futures: Vec<Pin<Box<Fut>>> = futures.into_iter().map(Box::pin).collect();
    let mut outputs: Vec<Option<Fut::Output>> = futures.iter().map(|_| None).collect();
    std::future::poll_fn(move |cx| {
        let mut done = true;
        for (future, output) in futures.iter_mut().zip(outputs.iter_mut()) {
            if output.is_none() {
                match future.as_mut().poll(cx) {
                    Poll::Ready(value) => *output = Some(value),
                    Poll::Pending => done = false,
                }
            }
        }
        if done {
            Poll::Ready(outputs.iter_mut().map(|o| o.take().expect("every future completed")).collect())
        } else {
            Poll::Pending
        }
    })
    .await
}
