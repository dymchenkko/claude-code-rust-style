//! Concurrent, retrying batch fetches on top of [`Fetcher`].

use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;

use crate::fetcher::{FetchError, FetchOptions, Fetcher};

/// Why the last attempt for a URL failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureKind {
    /// The attempt did not finish within [`FetchOptions::timeout`].
    Timeout,
    /// The fetcher returned an error.
    Fetch(FetchError),
}

/// A URL that could not be fetched after all allowed attempts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchFailure {
    /// How the final attempt failed.
    pub kind: FailureKind,
    /// Total number of attempts made, including the first one.
    pub attempts: u32,
}

impl fmt::Display for FetchFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            FailureKind::Timeout => {
                write!(f, "timed out after {} attempt(s)", self.attempts)
            }
            FailureKind::Fetch(err) => {
                write!(f, "{err} (after {} attempt(s))", self.attempts)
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

/// The outcome of fetching one URL: the body, or why it could not be fetched.
pub type FetchResult = Result<String, FetchFailure>;

/// Fetches every URL in `urls` using `fetcher`.
///
/// Returns one result per URL, in the same order as `urls`.
///
/// * At most `options.concurrency` fetches are in flight at once. A
///   concurrency of 0 is treated as 1.
/// * Each attempt is limited to `options.timeout`. A failed or timed-out
///   attempt is retried up to `options.retries` more times.
///
/// The fetches run on the task that awaits the returned future; nothing is
/// spawned. The future must be polled within a Tokio runtime with the time
/// driver enabled.
pub async fn fetch_all<F>(fetcher: &F, urls: &[&str], options: FetchOptions) -> Vec<FetchResult>
where
    F: Fetcher + ?Sized,
{
    let worker_count = options.concurrency.max(1).min(urls.len());
    let next_index = AtomicUsize::new(0);

    // Each worker repeatedly claims the next unfetched URL, so at most
    // `worker_count` fetches are ever in flight.
    let workers = (0..worker_count).map(|_| async {
        let mut done = Vec::new();
        loop {
            let index = next_index.fetch_add(1, Ordering::Relaxed);
            let Some(url) = urls.get(index) else {
                return done;
            };
            done.push((index, fetch_with_retries(fetcher, url, &options).await));
        }
    });

    let mut results: Vec<Option<FetchResult>> = vec![None; urls.len()];
    for (index, result) in join_all(workers).await.into_iter().flatten() {
        results[index] = Some(result);
    }
    results
        .into_iter()
        .map(|result| result.expect("every URL is claimed by exactly one worker"))
        .collect()
}

/// Fetches a single URL, retrying failures and timeouts as `options` allows.
async fn fetch_with_retries<F>(fetcher: &F, url: &str, options: &FetchOptions) -> FetchResult
where
    F: Fetcher + ?Sized,
{
    let mut retries_used: u32 = 0;
    loop {
        let kind = match tokio::time::timeout(options.timeout, fetcher.fetch(url)).await {
            Ok(Ok(body)) => return Ok(body),
            Ok(Err(err)) => FailureKind::Fetch(err),
            Err(_elapsed) => FailureKind::Timeout,
        };
        if retries_used >= options.retries {
            return Err(FetchFailure {
                kind,
                attempts: retries_used.saturating_add(1),
            });
        }
        retries_used += 1;
    }
}

/// Runs `futures` concurrently on the current task and collects their outputs
/// in order.
async fn join_all<I>(futures: I) -> Vec<<I::Item as Future>::Output>
where
    I: IntoIterator,
    I::Item: Future,
{
    let mut pending: Vec<Pin<Box<I::Item>>> = futures.into_iter().map(Box::pin).collect();
    let mut outputs: Vec<Option<<I::Item as Future>::Output>> =
        pending.iter().map(|_| None).collect();
    let mut remaining = pending.len();

    poll_fn(|cx| {
        for (future, output) in pending.iter_mut().zip(outputs.iter_mut()) {
            if output.is_some() {
                continue;
            }
            if let Poll::Ready(value) = future.as_mut().poll(cx) {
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
        /// Succeeds with `body` after `delay`.
        Ok { body: &'static str, delay: Duration },
        /// Fails with `message` after `delay`.
        Err {
            message: &'static str,
            delay: Duration,
        },
        /// Never finishes.
        Hang,
    }

    fn ok(body: &'static str) -> Step {
        Step::Ok {
            body,
            delay: Duration::ZERO,
        }
    }

    fn ok_after(body: &'static str, millis: u64) -> Step {
        Step::Ok {
            body,
            delay: Duration::from_millis(millis),
        }
    }

    fn err(message: &'static str) -> Step {
        Step::Err {
            message,
            delay: Duration::ZERO,
        }
    }

    /// A fake fetcher that plays back a scripted step per attempt.
    ///
    /// The last step of a script repeats for any further attempts.
    #[derive(Default)]
    struct FakeFetcher {
        scripts: HashMap<&'static str, Vec<Step>>,
        attempts: Mutex<HashMap<String, usize>>,
        in_flight: AtomicUsize,
        max_in_flight: AtomicUsize,
    }

    impl FakeFetcher {
        fn new(scripts: impl IntoIterator<Item = (&'static str, Vec<Step>)>) -> Self {
            Self {
                scripts: scripts.into_iter().collect(),
                ..Self::default()
            }
        }

        fn attempts(&self, url: &str) -> usize {
            self.attempts.lock().unwrap().get(url).copied().unwrap_or(0)
        }
    }

    /// Decrements the in-flight counter when an attempt ends or is cancelled.
    struct InFlightGuard<'a>(&'a AtomicUsize);

    impl Drop for InFlightGuard<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    impl Fetcher for FakeFetcher {
        fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
            Box::pin(async move {
                let attempt = {
                    let mut attempts = self.attempts.lock().unwrap();
                    let count = attempts.entry(url.to_string()).or_insert(0);
                    *count += 1;
                    *count - 1
                };
                let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                self.max_in_flight.fetch_max(now, Ordering::SeqCst);
                let _guard = InFlightGuard(&self.in_flight);

                let script = &self.scripts[url];
                let step = script[attempt.min(script.len() - 1)].clone();
                match step {
                    Step::Ok { body, delay } => {
                        tokio::time::sleep(delay).await;
                        Ok(body.to_string())
                    }
                    Step::Err { message, delay } => {
                        tokio::time::sleep(delay).await;
                        Err(FetchError {
                            message: message.to_string(),
                        })
                    }
                    Step::Hang => std::future::pending().await,
                }
            })
        }
    }

    fn options(concurrency: usize, retries: u32) -> FetchOptions {
        FetchOptions {
            concurrency,
            retries,
            timeout: Duration::from_secs(1),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn empty_input_returns_empty_output() {
        let fetcher = FakeFetcher::default();

        let results = fetch_all(&fetcher, &[], options(4, 0)).await;

        assert!(results.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn results_follow_input_order() {
        // Later URLs finish first.
        let fetcher = FakeFetcher::new([
            ("a", vec![ok_after("A", 300)]),
            ("b", vec![ok_after("B", 200)]),
            ("c", vec![ok_after("C", 100)]),
        ]);

        let results = fetch_all(&fetcher, &["a", "b", "c"], options(3, 0)).await;

        assert_eq!(
            results,
            vec![
                Ok("A".to_string()),
                Ok("B".to_string()),
                Ok("C".to_string())
            ]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn duplicate_urls_each_get_a_result() {
        let fetcher = FakeFetcher::new([("a", vec![ok("A")])]);

        let results = fetch_all(&fetcher, &["a", "a"], options(2, 0)).await;

        assert_eq!(results, vec![Ok("A".to_string()), Ok("A".to_string())]);
        assert_eq!(fetcher.attempts("a"), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn respects_concurrency_limit() {
        let urls = ["u0", "u1", "u2", "u3", "u4", "u5", "u6", "u7"];
        let fetcher = FakeFetcher::new(urls.map(|url| (url, vec![ok_after("x", 100)])));

        let start = tokio::time::Instant::now();
        let results = fetch_all(&fetcher, &urls, options(3, 0)).await;

        assert!(results.iter().all(Result::is_ok));
        assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 3);
        // 8 fetches, 3 at a time, 100ms each: 3 rounds.
        assert_eq!(start.elapsed(), Duration::from_millis(300));
    }

    #[tokio::test(start_paused = true)]
    async fn zero_concurrency_is_treated_as_one() {
        let fetcher = FakeFetcher::new([
            ("a", vec![ok_after("A", 100)]),
            ("b", vec![ok_after("B", 100)]),
        ]);

        let results = fetch_all(&fetcher, &["a", "b"], options(0, 0)).await;

        assert_eq!(results, vec![Ok("A".to_string()), Ok("B".to_string())]);
        assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn retries_errors_until_success() {
        let fetcher = FakeFetcher::new([("a", vec![err("boom"), err("boom"), ok("A")])]);

        let results = fetch_all(&fetcher, &["a"], options(1, 2)).await;

        assert_eq!(results, vec![Ok("A".to_string())]);
        assert_eq!(fetcher.attempts("a"), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn retries_timeouts_until_success() {
        let fetcher = FakeFetcher::new([("a", vec![Step::Hang, ok("A")])]);

        let start = tokio::time::Instant::now();
        let results = fetch_all(&fetcher, &["a"], options(1, 1)).await;

        assert_eq!(results, vec![Ok("A".to_string())]);
        assert_eq!(start.elapsed(), Duration::from_secs(1));
    }

    #[tokio::test(start_paused = true)]
    async fn reports_final_error_and_attempt_count() {
        let fetcher = FakeFetcher::new([("a", vec![Step::Hang, err("boom")])]);

        let results = fetch_all(&fetcher, &["a"], options(1, 2)).await;

        assert_eq!(
            results,
            vec![Err(FetchFailure {
                kind: FailureKind::Fetch(FetchError {
                    message: "boom".to_string(),
                }),
                attempts: 3,
            })]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn reports_final_timeout_and_attempt_count() {
        // An error first, then timeouts: the final failure is what's reported.
        let fetcher = FakeFetcher::new([("a", vec![err("boom"), Step::Hang])]);

        let results = fetch_all(&fetcher, &["a"], options(1, 2)).await;

        assert_eq!(
            results,
            vec![Err(FetchFailure {
                kind: FailureKind::Timeout,
                attempts: 3,
            })]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn zero_retries_makes_one_attempt() {
        let fetcher = FakeFetcher::new([("a", vec![err("boom"), ok("A")])]);

        let results = fetch_all(&fetcher, &["a"], options(1, 0)).await;

        assert_eq!(results[0].as_ref().unwrap_err().attempts, 1);
        assert_eq!(fetcher.attempts("a"), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn timeout_applies_per_attempt() {
        // Each attempt takes 600ms with a 1s timeout. Two attempts total 1.2s,
        // which must not trip the per-attempt limit.
        let fetcher = FakeFetcher::new([(
            "a",
            vec![
                Step::Err {
                    message: "slow failure",
                    delay: Duration::from_millis(600),
                },
                ok_after("A", 600),
            ],
        )]);

        let results = fetch_all(&fetcher, &["a"], options(1, 1)).await;

        assert_eq!(results, vec![Ok("A".to_string())]);
    }

    #[tokio::test(start_paused = true)]
    async fn timed_out_attempts_release_their_slot() {
        let fetcher = FakeFetcher::new([
            ("a", vec![Step::Hang]),
            ("b", vec![Step::Hang]),
            ("c", vec![ok("C")]),
        ]);

        let results = fetch_all(&fetcher, &["a", "b", "c"], options(2, 0)).await;

        assert!(results[0].is_err());
        assert!(results[1].is_err());
        assert_eq!(results[2], Ok("C".to_string()));
        assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn mixed_batch_reports_each_url_independently() {
        let fetcher = FakeFetcher::new([
            ("ok", vec![ok("body")]),
            ("bad", vec![err("nope")]),
            ("slow", vec![Step::Hang]),
        ]);

        let results = fetch_all(&fetcher, &["bad", "ok", "slow"], options(2, 1)).await;

        assert!(matches!(
            &results[0],
            Err(FetchFailure {
                kind: FailureKind::Fetch(_),
                attempts: 2
            })
        ));
        assert_eq!(results[1], Ok("body".to_string()));
        assert!(matches!(
            &results[2],
            Err(FetchFailure {
                kind: FailureKind::Timeout,
                attempts: 2
            })
        ));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn returned_future_is_send_and_works_on_multi_thread_runtime() {
        let fetcher = std::sync::Arc::new(FakeFetcher::new([("a", vec![ok("A")])]));

        let handle = tokio::spawn({
            let fetcher = fetcher.clone();
            async move { fetch_all(fetcher.as_ref(), &["a"], options(1, 0)).await }
        });

        assert_eq!(handle.await.unwrap(), vec![Ok("A".to_string())]);
    }

    #[test]
    fn failure_display_mentions_kind_and_attempts() {
        let timeout = FetchFailure {
            kind: FailureKind::Timeout,
            attempts: 2,
        };
        let error = FetchFailure {
            kind: FailureKind::Fetch(FetchError {
                message: "boom".to_string(),
            }),
            attempts: 1,
        };

        assert_eq!(timeout.to_string(), "timed out after 2 attempt(s)");
        assert_eq!(error.to_string(), "fetch failed: boom (after 1 attempt(s))");
    }
}
