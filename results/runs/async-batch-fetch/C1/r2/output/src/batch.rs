//! Concurrent, retrying batch fetches on top of a [`Fetcher`].

use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;

use crate::fetcher::{FetchError, FetchOptions, Fetcher};

/// The outcome of fetching one URL: the body, or why every attempt failed.
pub type FetchResult = Result<String, FetchFailure>;

/// Why the final attempt for a URL failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureKind {
    /// The final attempt did not finish within [`FetchOptions::timeout`].
    Timeout,
    /// The fetcher returned an error on the final attempt.
    Fetch(FetchError),
}

/// A URL that could not be fetched after all permitted attempts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchFailure {
    /// How the final attempt failed.
    pub kind: FailureKind,
    /// The total number of attempts made, including the first.
    pub attempts: u32,
}

impl fmt::Display for FetchFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            FailureKind::Timeout => {
                write!(f, "timed out on attempt {}", self.attempts)
            }
            FailureKind::Fetch(err) => {
                write!(f, "{err} (attempts: {})", self.attempts)
            }
        }
    }
}

impl std::error::Error for FetchFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            FailureKind::Timeout => None,
            FailureKind::Fetch(err) => Some(err),
        }
    }
}

/// Fetches every URL in `urls` with `fetcher` and returns one result per URL,
/// in input order.
///
/// At most `options.concurrency` fetches (treated as at least 1) are in
/// flight at once. Each attempt is limited to `options.timeout`; a failed or
/// timed-out attempt is retried up to `options.retries` more times.
///
/// The fetches run on the calling task rather than being spawned, so
/// `fetcher` need not be `'static`. The Tokio runtime driving this future
/// must have its time driver enabled.
pub async fn fetch_all<F>(fetcher: &F, urls: &[&str], options: FetchOptions) -> Vec<FetchResult>
where
    F: Fetcher + ?Sized,
{
    let worker_count = options.concurrency.max(1).min(urls.len());
    let next_index = AtomicUsize::new(0);

    // Each worker repeatedly claims the next unfetched URL, so at most
    // `worker_count` fetches are ever in flight.
    let workers = (0..worker_count)
        .map(|_| {
            let next_index = &next_index;
            Box::pin(async move {
                let mut done = Vec::new();
                loop {
                    let index = next_index.fetch_add(1, Ordering::Relaxed);
                    let Some(url) = urls.get(index) else {
                        break done;
                    };
                    done.push((index, fetch_with_retries(fetcher, url, options).await));
                }
            }) as Pin<Box<dyn Future<Output = _> + Send + '_>>
        })
        .collect();

    let mut slots: Vec<Option<FetchResult>> = vec![None; urls.len()];
    for (index, result) in join_all(workers).await.into_iter().flatten() {
        slots[index] = Some(result);
    }
    slots
        .into_iter()
        .map(|slot| slot.expect("every URL index is claimed by exactly one worker"))
        .collect()
}

/// Fetches one URL, retrying failed or timed-out attempts.
async fn fetch_with_retries<F>(fetcher: &F, url: &str, options: FetchOptions) -> FetchResult
where
    F: Fetcher + ?Sized,
{
    let max_attempts = options.retries.saturating_add(1);
    let mut attempts = 0;
    loop {
        attempts += 1;
        let kind = match tokio::time::timeout(options.timeout, fetcher.fetch(url)).await {
            Ok(Ok(body)) => return Ok(body),
            Ok(Err(err)) => FailureKind::Fetch(err),
            Err(_elapsed) => FailureKind::Timeout,
        };
        if attempts >= max_attempts {
            return Err(FetchFailure { kind, attempts });
        }
    }
}

/// Drives all `futures` concurrently and returns their outputs in order.
async fn join_all<T>(mut futures: Vec<Pin<Box<dyn Future<Output = T> + Send + '_>>>) -> Vec<T> {
    let mut outputs: Vec<Option<T>> = futures.iter().map(|_| None).collect();
    poll_fn(|cx| {
        let mut pending = false;
        for (future, output) in futures.iter_mut().zip(outputs.iter_mut()) {
            if output.is_some() {
                continue;
            }
            match future.as_mut().poll(cx) {
                Poll::Ready(value) => *output = Some(value),
                Poll::Pending => pending = true,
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
        .map(|output| output.expect("all futures completed"))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;
    use crate::fetcher::FetchFuture;

    /// What a fake fetch attempt does.
    #[derive(Clone)]
    enum Step {
        /// Succeeds with the given body after the delay.
        Ok(&'static str, Duration),
        /// Fails with the given message after the delay.
        Err(&'static str, Duration),
    }

    /// A fetcher that plays back a per-URL script of attempts and records
    /// concurrency. The last step for a URL repeats once the script runs out.
    #[derive(Default)]
    struct ScriptedFetcher {
        scripts: HashMap<&'static str, Vec<Step>>,
        calls: Mutex<HashMap<String, usize>>,
        in_flight: AtomicUsize,
        max_in_flight: AtomicUsize,
    }

    impl ScriptedFetcher {
        fn with(mut self, url: &'static str, steps: Vec<Step>) -> Self {
            self.scripts.insert(url, steps);
            self
        }

        fn calls(&self, url: &str) -> usize {
            self.calls.lock().unwrap().get(url).copied().unwrap_or(0)
        }
    }

    /// Decrements the in-flight counter even if the attempt is cancelled.
    struct InFlightGuard<'a>(&'a AtomicUsize);

    impl Drop for InFlightGuard<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    impl Fetcher for ScriptedFetcher {
        fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
            Box::pin(async move {
                let attempt = {
                    let mut calls = self.calls.lock().unwrap();
                    let count = calls.entry(url.to_string()).or_insert(0);
                    *count += 1;
                    *count - 1
                };
                let script = &self.scripts[url];
                let step = script[attempt.min(script.len() - 1)].clone();

                let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                self.max_in_flight.fetch_max(now, Ordering::SeqCst);
                let _guard = InFlightGuard(&self.in_flight);

                match step {
                    Step::Ok(body, delay) => {
                        tokio::time::sleep(delay).await;
                        Ok(body.to_string())
                    }
                    Step::Err(message, delay) => {
                        tokio::time::sleep(delay).await;
                        Err(FetchError {
                            message: message.to_string(),
                        })
                    }
                }
            })
        }
    }

    const MS: Duration = Duration::from_millis(1);

    fn options(concurrency: usize, retries: u32, timeout_ms: u64) -> FetchOptions {
        FetchOptions {
            concurrency,
            retries,
            timeout: Duration::from_millis(timeout_ms),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn returns_results_in_input_order() {
        // Later URLs finish first, so order must come from the input.
        let fetcher = ScriptedFetcher::default()
            .with("a", vec![Step::Ok("A", 30 * MS)])
            .with("b", vec![Step::Ok("B", 20 * MS)])
            .with("c", vec![Step::Ok("C", 10 * MS)]);

        let results = fetch_all(&fetcher, &["a", "b", "c"], options(3, 0, 100)).await;

        assert_eq!(
            results,
            vec![Ok("A".into()), Ok("B".into()), Ok("C".into())]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn empty_input_returns_empty_output() {
        let fetcher = ScriptedFetcher::default();

        let results = fetch_all(&fetcher, &[], options(4, 2, 100)).await;

        assert!(results.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn limits_concurrency() {
        let urls = ["u0", "u1", "u2", "u3", "u4", "u5", "u6", "u7"];
        let fetcher = urls.iter().fold(ScriptedFetcher::default(), |f, url| {
            f.with(url, vec![Step::Ok("x", 10 * MS)])
        });

        let start = tokio::time::Instant::now();
        let results = fetch_all(&fetcher, &urls, options(3, 0, 100)).await;

        assert!(results.iter().all(Result::is_ok));
        assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 3);
        // 8 URLs, 3 at a time, 10ms each: three waves.
        assert_eq!(start.elapsed(), 30 * MS);
    }

    #[tokio::test(start_paused = true)]
    async fn zero_concurrency_is_treated_as_one() {
        let fetcher = ScriptedFetcher::default()
            .with("a", vec![Step::Ok("A", 10 * MS)])
            .with("b", vec![Step::Ok("B", 10 * MS)]);

        let results = fetch_all(&fetcher, &["a", "b"], options(0, 0, 100)).await;

        assert_eq!(results, vec![Ok("A".into()), Ok("B".into())]);
        assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn retries_until_success() {
        let fetcher = ScriptedFetcher::default().with(
            "a",
            vec![
                Step::Err("boom", MS),
                Step::Ok("slow", 500 * MS),
                Step::Ok("A", MS),
            ],
        );

        let results = fetch_all(&fetcher, &["a"], options(1, 2, 100)).await;

        assert_eq!(results, vec![Ok("A".into())]);
        assert_eq!(fetcher.calls("a"), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn reports_fetch_error_after_last_attempt() {
        let fetcher = ScriptedFetcher::default()
            .with("a", vec![Step::Ok("slow", 500 * MS), Step::Err("boom", MS)]);

        let results = fetch_all(&fetcher, &["a"], options(1, 2, 100)).await;

        let expected = FetchFailure {
            kind: FailureKind::Fetch(FetchError {
                message: "boom".into(),
            }),
            attempts: 3,
        };
        assert_eq!(results, vec![Err(expected)]);
        assert_eq!(fetcher.calls("a"), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn reports_timeout_after_last_attempt() {
        let fetcher = ScriptedFetcher::default()
            .with("a", vec![Step::Err("boom", MS), Step::Ok("slow", 500 * MS)]);

        let start = tokio::time::Instant::now();
        let results = fetch_all(&fetcher, &["a"], options(1, 1, 100)).await;

        assert_eq!(
            results,
            vec![Err(FetchFailure {
                kind: FailureKind::Timeout,
                attempts: 2
            })]
        );
        // The timed-out attempt is abandoned at the deadline.
        assert_eq!(start.elapsed(), 101 * MS);
        assert_eq!(fetcher.in_flight.load(Ordering::SeqCst), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn zero_retries_means_one_attempt() {
        let fetcher = ScriptedFetcher::default().with("a", vec![Step::Err("boom", MS)]);

        let results = fetch_all(&fetcher, &["a"], options(1, 0, 100)).await;

        assert_eq!(results[0].as_ref().unwrap_err().attempts, 1);
        assert_eq!(fetcher.calls("a"), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn failures_do_not_affect_other_urls() {
        let fetcher = ScriptedFetcher::default()
            .with("bad", vec![Step::Err("boom", MS)])
            .with("good", vec![Step::Ok("G", MS)]);

        let results = fetch_all(&fetcher, &["bad", "good"], options(2, 1, 100)).await;

        assert!(results[0].is_err());
        assert_eq!(results[1], Ok("G".into()));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn future_is_send_and_works_on_multi_thread_runtime() {
        let fetcher = std::sync::Arc::new(
            ScriptedFetcher::default()
                .with("a", vec![Step::Ok("A", MS)])
                .with("b", vec![Step::Ok("B", MS)]),
        );

        let handle = tokio::spawn({
            let fetcher = fetcher.clone();
            async move { fetch_all(&*fetcher, &["a", "b"], options(2, 0, 1000)).await }
        });

        assert_eq!(handle.await.unwrap(), vec![Ok("A".into()), Ok("B".into())]);
    }

    #[test]
    fn failure_display_mentions_attempts() {
        let timeout = FetchFailure {
            kind: FailureKind::Timeout,
            attempts: 3,
        };
        let fetch = FetchFailure {
            kind: FailureKind::Fetch(FetchError {
                message: "boom".into(),
            }),
            attempts: 2,
        };

        assert_eq!(timeout.to_string(), "timed out on attempt 3");
        assert_eq!(fetch.to_string(), "fetch failed: boom (attempts: 2)");
    }
}
