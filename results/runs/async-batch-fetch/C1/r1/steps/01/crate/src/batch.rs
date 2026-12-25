//! Concurrent, retrying batch fetches built on [`Fetcher`].

use std::error::Error;
use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;

use crate::fetcher::{FetchError, FetchOptions, Fetcher};

/// Why the last attempt for a URL failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureCause {
    /// The attempt did not finish within [`FetchOptions::timeout`].
    TimedOut,
    /// The fetcher returned an error.
    Fetcher(FetchError),
}

/// A URL that could not be fetched after all permitted attempts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchFailure {
    /// The number of attempts made, including the first one.
    pub attempts: u32,
    /// Why the final attempt failed.
    pub cause: FailureCause,
}

impl FetchFailure {
    /// Returns `true` if the final attempt timed out.
    pub fn is_timeout(&self) -> bool {
        matches!(self.cause, FailureCause::TimedOut)
    }
}

impl fmt::Display for FetchFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let plural = if self.attempts == 1 { "" } else { "s" };
        match &self.cause {
            FailureCause::TimedOut => {
                write!(f, "timed out after {} attempt{plural}", self.attempts)
            }
            FailureCause::Fetcher(err) => {
                write!(f, "{err} (after {} attempt{plural})", self.attempts)
            }
        }
    }
}

impl Error for FetchFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.cause {
            FailureCause::TimedOut => None,
            FailureCause::Fetcher(err) => Some(err),
        }
    }
}

/// The outcome of fetching one URL: its body, or why it could not be fetched.
pub type FetchResult = Result<String, FetchFailure>;

/// Fetches every URL in `urls` and returns one result per URL, in input
/// order.
///
/// At most `options.concurrency` fetches are in flight at once; a value of 0
/// is treated as 1. Each attempt is limited to `options.timeout`, and a
/// failed or timed-out attempt is retried up to `options.retries` times.
///
/// The returned future must be polled inside a Tokio runtime with the time
/// driver enabled, because timeouts use [`tokio::time`].
pub async fn fetch_all<F>(fetcher: &F, urls: &[&str], options: FetchOptions) -> Vec<FetchResult>
where
    F: Fetcher + ?Sized,
{
    let worker_count = options.concurrency.max(1).min(urls.len());
    let next_index = AtomicUsize::new(0);

    // Each worker repeatedly claims the next unfetched URL, so no more than
    // `worker_count` fetches are ever in flight.
    let workers = (0..worker_count)
        .map(|_| async {
            let mut completed = Vec::new();
            loop {
                let index = next_index.fetch_add(1, Ordering::Relaxed);
                let Some(url) = urls.get(index) else {
                    break;
                };
                completed.push((index, fetch_with_retries(fetcher, url, &options).await));
            }
            completed
        })
        .collect();

    let mut results: Vec<Option<FetchResult>> = (0..urls.len()).map(|_| None).collect();
    for (index, result) in join_all(workers).await.into_iter().flatten() {
        results[index] = Some(result);
    }
    results
        .into_iter()
        .map(|result| result.expect("every URL index is claimed by exactly one worker"))
        .collect()
}

/// Fetches `url`, retrying failures and timeouts as `options` allows.
async fn fetch_with_retries<F>(fetcher: &F, url: &str, options: &FetchOptions) -> FetchResult
where
    F: Fetcher + ?Sized,
{
    let max_attempts = options.retries.saturating_add(1);
    let mut attempts = 0;
    loop {
        attempts += 1;
        let cause = match tokio::time::timeout(options.timeout, fetcher.fetch(url)).await {
            Ok(Ok(body)) => return Ok(body),
            Ok(Err(err)) => FailureCause::Fetcher(err),
            Err(_elapsed) => FailureCause::TimedOut,
        };
        if attempts >= max_attempts {
            return Err(FetchFailure { attempts, cause });
        }
    }
}

/// Drives all `futures` concurrently and returns their outputs in order.
async fn join_all<T: Future>(futures: Vec<T>) -> Vec<T::Output> {
    let mut pending: Vec<Option<Pin<Box<T>>>> =
        futures.into_iter().map(|f| Some(Box::pin(f))).collect();
    let mut outputs: Vec<Option<T::Output>> = pending.iter().map(|_| None).collect();

    poll_fn(|cx| {
        let mut all_done = true;
        for (slot, output) in pending.iter_mut().zip(outputs.iter_mut()) {
            if let Some(future) = slot {
                match future.as_mut().poll(cx) {
                    Poll::Ready(value) => {
                        *output = Some(value);
                        *slot = None;
                    }
                    Poll::Pending => all_done = false,
                }
            }
        }
        if all_done {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;

    outputs
        .into_iter()
        .map(|output| output.expect("every future has completed"))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;
    use crate::fetcher::FetchFuture;

    /// What a [`FakeFetcher`] does on one attempt.
    #[derive(Clone)]
    enum Step {
        /// Succeeds with the given body after the given delay.
        Ok(Duration, &'static str),
        /// Fails with the given message after the given delay.
        Err(Duration, &'static str),
    }

    const SHORT: Duration = Duration::from_millis(10);
    const LONG: Duration = Duration::from_secs(60);
    const TIMEOUT: Duration = Duration::from_secs(1);

    /// A fetcher that follows a per-URL script and records its activity.
    #[derive(Default)]
    struct FakeFetcher {
        state: Mutex<FakeState>,
    }

    #[derive(Default)]
    struct FakeState {
        /// Remaining steps per URL; the last step repeats forever.
        scripts: HashMap<String, Vec<Step>>,
        attempts: HashMap<String, u32>,
        in_flight: usize,
        max_in_flight: usize,
    }

    impl FakeFetcher {
        fn with_script(self, url: &str, steps: Vec<Step>) -> Self {
            self.state
                .lock()
                .unwrap()
                .scripts
                .insert(url.to_owned(), steps);
            self
        }

        fn attempts(&self, url: &str) -> u32 {
            self.state
                .lock()
                .unwrap()
                .attempts
                .get(url)
                .copied()
                .unwrap_or(0)
        }

        fn max_in_flight(&self) -> usize {
            self.state.lock().unwrap().max_in_flight
        }
    }

    /// Decrements the in-flight count even if the attempt is cancelled.
    struct InFlightGuard<'a>(&'a Mutex<FakeState>);

    impl Drop for InFlightGuard<'_> {
        fn drop(&mut self) {
            self.0.lock().unwrap().in_flight -= 1;
        }
    }

    impl Fetcher for FakeFetcher {
        fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
            Box::pin(async move {
                let step = {
                    let mut state = self.state.lock().unwrap();
                    *state.attempts.entry(url.to_owned()).or_default() += 1;
                    state.in_flight += 1;
                    state.max_in_flight = state.max_in_flight.max(state.in_flight);
                    let steps = state.scripts.entry(url.to_owned()).or_default();
                    match steps.len() {
                        0 => Step::Ok(SHORT, "default body"),
                        1 => steps[0].clone(),
                        _ => steps.remove(0),
                    }
                };
                let _guard = InFlightGuard(&self.state);
                match step {
                    Step::Ok(delay, body) => {
                        tokio::time::sleep(delay).await;
                        Ok(body.to_owned())
                    }
                    Step::Err(delay, message) => {
                        tokio::time::sleep(delay).await;
                        Err(FetchError {
                            message: message.to_owned(),
                        })
                    }
                }
            })
        }
    }

    fn options(concurrency: usize, retries: u32) -> FetchOptions {
        FetchOptions {
            concurrency,
            retries,
            timeout: TIMEOUT,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn returns_results_in_input_order() {
        // Earlier URLs finish later, so completion order differs from input.
        let fetcher = FakeFetcher::default()
            .with_script("a", vec![Step::Ok(Duration::from_millis(30), "A")])
            .with_script("b", vec![Step::Ok(Duration::from_millis(20), "B")])
            .with_script("c", vec![Step::Ok(Duration::from_millis(10), "C")]);

        let results = fetch_all(&fetcher, &["a", "b", "c"], options(3, 0)).await;

        assert_eq!(
            results,
            vec![Ok("A".to_owned()), Ok("B".to_owned()), Ok("C".to_owned())]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn empty_input_returns_empty_output() {
        let fetcher = FakeFetcher::default();

        let results = fetch_all(&fetcher, &[], options(4, 2)).await;

        assert!(results.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn limits_fetches_in_flight() {
        let fetcher = FakeFetcher::default();
        let urls: Vec<String> = (0..10).map(|i| format!("url{i}")).collect();
        let urls: Vec<&str> = urls.iter().map(String::as_str).collect();

        let results = fetch_all(&fetcher, &urls, options(3, 0)).await;

        assert_eq!(results.len(), 10);
        assert!(results.iter().all(Result::is_ok));
        assert_eq!(fetcher.max_in_flight(), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn treats_zero_concurrency_as_one() {
        let fetcher = FakeFetcher::default();

        let results = fetch_all(&fetcher, &["a", "b", "c"], options(0, 0)).await;

        assert!(results.iter().all(Result::is_ok));
        assert_eq!(fetcher.max_in_flight(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn retries_until_success() {
        let fetcher = FakeFetcher::default().with_script(
            "a",
            vec![
                Step::Err(SHORT, "boom"),
                Step::Ok(LONG, "too slow"),
                Step::Ok(SHORT, "body"),
            ],
        );

        let results = fetch_all(&fetcher, &["a"], options(1, 2)).await;

        assert_eq!(results, vec![Ok("body".to_owned())]);
        assert_eq!(fetcher.attempts("a"), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn reports_fetcher_error_after_last_attempt() {
        let fetcher = FakeFetcher::default().with_script(
            "a",
            vec![Step::Ok(LONG, "too slow"), Step::Err(SHORT, "boom")],
        );

        let results = fetch_all(&fetcher, &["a"], options(1, 2)).await;

        let failure = results[0].clone().unwrap_err();
        assert_eq!(failure.attempts, 3);
        assert_eq!(
            failure.cause,
            FailureCause::Fetcher(FetchError {
                message: "boom".to_owned()
            })
        );
        assert!(!failure.is_timeout());
        assert!(failure.source().is_some());
        assert_eq!(fetcher.attempts("a"), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn reports_timeout_after_last_attempt() {
        let fetcher = FakeFetcher::default().with_script(
            "a",
            vec![Step::Err(SHORT, "boom"), Step::Ok(LONG, "too slow")],
        );

        let results = fetch_all(&fetcher, &["a"], options(1, 1)).await;

        let failure = results[0].clone().unwrap_err();
        assert_eq!(failure.attempts, 2);
        assert_eq!(failure.cause, FailureCause::TimedOut);
        assert!(failure.is_timeout());
        assert_eq!(failure.to_string(), "timed out after 2 attempts");
    }

    #[tokio::test(start_paused = true)]
    async fn zero_retries_makes_one_attempt() {
        let fetcher = FakeFetcher::default().with_script("a", vec![Step::Err(SHORT, "boom")]);

        let results = fetch_all(&fetcher, &["a"], options(1, 0)).await;

        let failure = results[0].clone().unwrap_err();
        assert_eq!(failure.attempts, 1);
        assert_eq!(failure.to_string(), "fetch failed: boom (after 1 attempt)");
        assert_eq!(fetcher.attempts("a"), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn failures_do_not_affect_other_urls() {
        let fetcher = FakeFetcher::default()
            .with_script("bad", vec![Step::Err(SHORT, "boom")])
            .with_script("good", vec![Step::Ok(SHORT, "body")]);

        let results = fetch_all(&fetcher, &["bad", "good"], options(2, 1)).await;

        assert!(results[0].is_err());
        assert_eq!(results[1], Ok("body".to_owned()));
    }

    #[tokio::test(start_paused = true)]
    async fn accepts_trait_objects() {
        let fetcher = FakeFetcher::default();
        let fetcher: &dyn Fetcher = &fetcher;

        let results = fetch_all(fetcher, &["a"], options(1, 0)).await;

        assert_eq!(results, vec![Ok("default body".to_owned())]);
    }

    #[test]
    fn future_is_send() {
        fn assert_send<T: Send>(_: T) {}
        let fetcher = FakeFetcher::default();
        assert_send(fetch_all(&fetcher, &["a"], options(1, 0)));
    }
}
