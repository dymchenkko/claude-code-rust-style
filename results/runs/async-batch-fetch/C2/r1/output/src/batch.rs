//! Concurrent, bounded, retrying batch fetches.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};

use crate::fetcher::{FetchError, FetchOptions, Fetcher};

/// The final failure of one URL in a [`fetch_all`] batch, after all attempts
/// were used up.
///
/// Use [`is_timeout`](Self::is_timeout) and
/// [`fetch_error`](Self::fetch_error) to find out how the last attempt failed,
/// and [`attempts`](Self::attempts) for how many attempts were made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchFetchError {
    url: String,
    attempts: u32,
    kind: ErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ErrorKind {
    Timeout,
    Fetch(FetchError),
}

impl BatchFetchError {
    /// The URL that could not be fetched.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// How many attempts were made in total, including the first one.
    #[must_use]
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// Returns `true` if the last attempt exceeded [`FetchOptions::timeout`].
    #[must_use]
    pub fn is_timeout(&self) -> bool {
        matches!(self.kind, ErrorKind::Timeout)
    }

    /// Returns the error reported by the [`Fetcher`] on the last attempt, or
    /// `None` if the last attempt timed out.
    #[must_use]
    pub fn fetch_error(&self) -> Option<&FetchError> {
        match &self.kind {
            ErrorKind::Timeout => None,
            ErrorKind::Fetch(e) => Some(e),
        }
    }
}

impl fmt::Display for BatchFetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let noun = if self.attempts == 1 {
            "attempt"
        } else {
            "attempts"
        };
        write!(
            f,
            "fetching {} failed after {} {noun}: ",
            self.url, self.attempts
        )?;
        match &self.kind {
            ErrorKind::Timeout => f.write_str("timed out"),
            ErrorKind::Fetch(e) => fmt::Display::fmt(e, f),
        }
    }
}

impl std::error::Error for BatchFetchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.fetch_error().map(|e| e as _)
    }
}

/// Fetches every URL in `urls` and returns one result per URL, in input order.
///
/// - At most `options.concurrency` fetches are in flight at once. A value of
///   `0` is treated as `1`.
/// - Each attempt is limited to `options.timeout`.
/// - A failed or timed-out attempt is retried up to `options.retries` more
///   times. A URL that still fails yields a [`BatchFetchError`] describing the
///   last attempt.
///
/// All fetches run inside the returned future; nothing is spawned, so the
/// fetcher only needs to be borrowed. Dropping the future cancels all
/// outstanding fetches.
///
/// # Panics
///
/// Must be polled inside a Tokio runtime with the time driver enabled (the
/// per-attempt timeout uses [`tokio::time::timeout`]); otherwise it panics.
/// Panics from the fetcher propagate to the caller.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use batchfetch::{fetch_all, FetchFuture, FetchOptions, Fetcher};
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
/// assert_eq!(results[0].as_deref(), Ok("body of a"));
/// assert_eq!(results[1].as_deref(), Ok("body of b"));
/// # }
/// ```
pub async fn fetch_all<F>(
    fetcher: &F,
    urls: &[&str],
    options: FetchOptions,
) -> Vec<Result<String, BatchFetchError>>
where
    F: Fetcher + ?Sized,
{
    let workers = options.concurrency.max(1).min(urls.len());
    let next = AtomicUsize::new(0);

    // A fixed pool of workers pulls URL indices from a shared counter, so the
    // concurrency limit holds without a semaphore and without spawning.
    let worker = || async {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(url) = urls.get(index) else { break };
            done.push((index, fetch_with_retries(fetcher, url, options).await));
        }
        done
    };

    let finished = JoinAll::new((0..workers).map(|_| worker())).await;

    let mut results: Vec<Option<Result<String, BatchFetchError>>> =
        (0..urls.len()).map(|_| None).collect();
    for (index, result) in finished.into_iter().flatten() {
        results[index] = Some(result);
    }
    results
        .into_iter()
        .map(|r| r.expect("every index is claimed by exactly one worker"))
        .collect()
}

async fn fetch_with_retries<F>(
    fetcher: &F,
    url: &str,
    options: FetchOptions,
) -> Result<String, BatchFetchError>
where
    F: Fetcher + ?Sized,
{
    let max_attempts = options.retries.saturating_add(1);
    let mut attempts = 0;
    loop {
        attempts += 1;
        let kind = match tokio::time::timeout(options.timeout, fetcher.fetch(url)).await {
            Ok(Ok(body)) => return Ok(body),
            Ok(Err(e)) => ErrorKind::Fetch(e),
            Err(_elapsed) => ErrorKind::Timeout,
        };
        if attempts >= max_attempts {
            return Err(BatchFetchError {
                url: (*url).to_owned(),
                attempts,
                kind,
            });
        }
    }
}

/// Polls a set of futures concurrently on the current task and collects their
/// outputs in order.
struct JoinAll<Fut: Future> {
    slots: Vec<Slot<Fut>>,
}

enum Slot<Fut: Future> {
    Pending(Pin<Box<Fut>>),
    Done(Option<Fut::Output>),
}

impl<Fut: Future> JoinAll<Fut> {
    fn new(futures: impl IntoIterator<Item = Fut>) -> Self {
        Self {
            slots: futures
                .into_iter()
                .map(|f| Slot::Pending(Box::pin(f)))
                .collect(),
        }
    }
}

// Futures are boxed, so `JoinAll` never relies on being pinned itself.
impl<Fut: Future> Unpin for JoinAll<Fut> {}

impl<Fut: Future> Future for JoinAll<Fut> {
    type Output = Vec<Fut::Output>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut all_done = true;
        for slot in &mut self.slots {
            if let Slot::Pending(fut) = slot {
                match fut.as_mut().poll(cx) {
                    Poll::Ready(out) => *slot = Slot::Done(Some(out)),
                    Poll::Pending => all_done = false,
                }
            }
        }
        if !all_done {
            return Poll::Pending;
        }
        let outputs = self
            .slots
            .iter_mut()
            .map(|slot| match slot {
                Slot::Done(out) => out.take().expect("JoinAll polled after completion"),
                Slot::Pending(_) => unreachable!("all slots are done"),
            })
            .collect();
        Poll::Ready(outputs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetcher::FetchFuture;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::Duration;
    use tokio::time::sleep;

    /// What one attempt of a scripted URL does.
    #[derive(Clone)]
    enum Step {
        Ok(&'static str),
        Err(&'static str),
        /// Sleeps for the given time, then succeeds.
        Slow(Duration, &'static str),
    }

    /// A fake fetcher that replays a per-URL script and records concurrency.
    #[derive(Default)]
    struct FakeFetcher {
        scripts: HashMap<&'static str, Vec<Step>>,
        calls: Mutex<HashMap<String, usize>>,
        in_flight: AtomicUsize,
        max_in_flight: AtomicUsize,
    }

    impl FakeFetcher {
        fn with(mut self, url: &'static str, steps: Vec<Step>) -> Self {
            self.scripts.insert(url, steps);
            self
        }

        fn calls(&self, url: &str) -> usize {
            self.calls.lock().unwrap().get(url).copied().unwrap_or(0)
        }
    }

    impl Fetcher for FakeFetcher {
        fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
            Box::pin(async move {
                let attempt = {
                    let mut calls = self.calls.lock().unwrap();
                    let n = calls.entry(url.to_owned()).or_default();
                    *n += 1;
                    *n - 1
                };
                let script = &self.scripts[url];
                let step = script[attempt.min(script.len() - 1)].clone();

                let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                self.max_in_flight.fetch_max(now, Ordering::SeqCst);
                let _guard = InFlightGuard(&self.in_flight);

                match step {
                    Step::Ok(body) => Ok(body.to_owned()),
                    Step::Err(message) => Err(FetchError {
                        message: message.to_owned(),
                    }),
                    Step::Slow(delay, body) => {
                        sleep(delay).await;
                        Ok(body.to_owned())
                    }
                }
            })
        }
    }

    /// Decrements the in-flight counter when an attempt ends or is cancelled.
    struct InFlightGuard<'g>(&'g AtomicUsize);

    impl Drop for InFlightGuard<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    fn options(concurrency: usize, retries: u32) -> FetchOptions {
        FetchOptions {
            concurrency,
            retries,
            timeout: Duration::from_secs(1),
        }
    }

    const fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[tokio::test]
    async fn empty_input_yields_empty_output() {
        let results = fetch_all(&FakeFetcher::default(), &[], options(4, 0)).await;
        assert!(results.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn results_follow_input_order_not_completion_order() {
        let fetcher = FakeFetcher::default()
            .with("slow", vec![Step::Slow(ms(300), "s")])
            .with("medium", vec![Step::Slow(ms(200), "m")])
            .with("fast", vec![Step::Slow(ms(100), "f")]);
        let results = fetch_all(&fetcher, &["slow", "medium", "fast"], options(3, 0)).await;
        let bodies: Vec<_> = results.into_iter().map(Result::unwrap).collect();
        assert_eq!(bodies, ["s", "m", "f"]);
    }

    #[tokio::test(start_paused = true)]
    async fn duplicate_urls_each_get_a_result() {
        let fetcher = FakeFetcher::default().with("a", vec![Step::Ok("a")]);
        let results = fetch_all(&fetcher, &["a", "a", "a"], options(2, 0)).await;
        assert_eq!(results.len(), 3);
        assert!(results.iter().all(|r| r.as_deref() == Ok("a")));
        assert_eq!(fetcher.calls("a"), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn concurrency_is_bounded_and_fully_used() {
        let urls: Vec<String> = (0..10).map(|i| format!("u{i}")).collect();
        let mut fetcher = FakeFetcher::default();
        for url in &urls {
            let url: &'static str = Box::leak(url.clone().into_boxed_str());
            fetcher = fetcher.with(url, vec![Step::Slow(ms(100), "ok")]);
        }
        let refs: Vec<&str> = urls.iter().map(String::as_str).collect();

        let start = tokio::time::Instant::now();
        let results = fetch_all(&fetcher, &refs, options(3, 0)).await;

        assert!(results.iter().all(Result::is_ok));
        assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 3);
        // 10 jobs of 100ms with 3 slots need 4 rounds.
        assert_eq!(start.elapsed(), ms(400));
    }

    #[tokio::test(start_paused = true)]
    async fn zero_concurrency_is_treated_as_one() {
        let fetcher = FakeFetcher::default()
            .with("a", vec![Step::Slow(ms(10), "a")])
            .with("b", vec![Step::Slow(ms(10), "b")]);
        let results = fetch_all(&fetcher, &["a", "b"], options(0, 0)).await;
        assert!(results.iter().all(Result::is_ok));
        assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn failure_then_success_is_retried() {
        let fetcher = FakeFetcher::default().with(
            "a",
            vec![
                Step::Err("boom"),
                Step::Slow(ms(5000), "late"),
                Step::Ok("ok"),
            ],
        );
        let results = fetch_all(&fetcher, &["a"], options(1, 2)).await;
        assert_eq!(results[0].as_deref(), Ok("ok"));
        assert_eq!(fetcher.calls("a"), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn final_fetch_error_is_reported_with_attempt_count() {
        let fetcher = FakeFetcher::default().with(
            "a",
            vec![
                Step::Slow(ms(5000), "late"),
                Step::Err("first"),
                Step::Err("last"),
            ],
        );
        let results = fetch_all(&fetcher, &["a"], options(1, 2)).await;
        let err = results[0].as_ref().unwrap_err();

        assert!(!err.is_timeout());
        assert_eq!(err.fetch_error().unwrap().message, "last");
        assert_eq!(err.attempts(), 3);
        assert_eq!(err.url(), "a");
        assert_eq!(fetcher.calls("a"), 3);
        assert!(std::error::Error::source(err).is_some());
        assert_eq!(
            err.to_string(),
            "fetching a failed after 3 attempts: fetch failed: last"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn final_timeout_is_reported_as_timeout() {
        let fetcher =
            FakeFetcher::default().with("a", vec![Step::Err("boom"), Step::Slow(ms(5000), "late")]);
        let start = tokio::time::Instant::now();
        let results = fetch_all(&fetcher, &["a"], options(1, 1)).await;
        let err = results[0].as_ref().unwrap_err();

        assert!(err.is_timeout());
        assert!(err.fetch_error().is_none());
        assert_eq!(err.attempts(), 2);
        assert!(std::error::Error::source(err).is_none());
        assert_eq!(
            err.to_string(),
            "fetching a failed after 2 attempts: timed out"
        );
        // The slow attempt was cut off at the 1s timeout.
        assert_eq!(start.elapsed(), Duration::from_secs(1));
        assert_eq!(fetcher.in_flight.load(Ordering::SeqCst), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn zero_retries_means_one_attempt() {
        let fetcher = FakeFetcher::default().with("a", vec![Step::Err("boom")]);
        let results = fetch_all(&fetcher, &["a"], options(1, 0)).await;
        let err = results[0].as_ref().unwrap_err();
        assert_eq!(err.attempts(), 1);
        assert_eq!(fetcher.calls("a"), 1);
        assert_eq!(
            err.to_string(),
            "fetching a failed after 1 attempt: fetch failed: boom"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn one_failing_url_does_not_affect_others() {
        let fetcher = FakeFetcher::default()
            .with("good", vec![Step::Ok("g")])
            .with("bad", vec![Step::Err("nope")]);
        let results = fetch_all(&fetcher, &["good", "bad", "good"], options(2, 1)).await;
        assert_eq!(results[0].as_deref(), Ok("g"));
        assert_eq!(results[1].as_ref().unwrap_err().attempts(), 2);
        assert_eq!(results[2].as_deref(), Ok("g"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn works_with_dyn_fetcher_and_is_send() {
        let fetcher: std::sync::Arc<dyn Fetcher> =
            std::sync::Arc::new(FakeFetcher::default().with("a", vec![Step::Ok("a")]));
        // Spawning requires the future to be `Send`.
        let results =
            tokio::spawn(async move { fetch_all(fetcher.as_ref(), &["a"], options(2, 0)).await })
                .await
                .unwrap();
        assert_eq!(results[0].as_deref(), Ok("a"));
    }
}
