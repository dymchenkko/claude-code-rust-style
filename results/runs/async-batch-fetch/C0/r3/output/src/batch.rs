//! Bounded-concurrency batch fetching with per-attempt timeouts and retries.

use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;

use crate::fetcher::{FetchError, FetchOptions, Fetcher};

/// Why the final attempt for a URL failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureKind {
    /// The last attempt did not finish within [`FetchOptions::timeout`].
    TimedOut,
    /// The last attempt returned an error from the fetcher.
    Fetch(FetchError),
}

/// A URL that could not be fetched after all permitted attempts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchFailure {
    /// How the last attempt failed.
    pub kind: FailureKind,
    /// Total attempts made, including the first (always at least 1).
    pub attempts: u32,
}

impl FetchFailure {
    /// Returns `true` if the last attempt timed out.
    pub fn is_timeout(&self) -> bool {
        matches!(self.kind, FailureKind::TimedOut)
    }
}

impl fmt::Display for FetchFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let plural = if self.attempts == 1 { "" } else { "s" };
        match &self.kind {
            FailureKind::TimedOut => {
                write!(f, "timed out after {} attempt{plural}", self.attempts)
            }
            FailureKind::Fetch(e) => {
                write!(f, "{e} (after {} attempt{plural})", self.attempts)
            }
        }
    }
}

impl std::error::Error for FetchFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            FailureKind::TimedOut => None,
            FailureKind::Fetch(e) => Some(e),
        }
    }
}

/// Fetches every URL in `urls`, returning one result per URL in input order.
///
/// * At most `options.concurrency` fetches are in flight at once (a value of
///   0 is treated as 1).
/// * Each attempt is limited to `options.timeout`. A failed or timed-out
///   attempt is retried up to `options.retries` more times.
/// * A URL that fails on its last attempt yields a [`FetchFailure`] saying
///   whether that attempt timed out or errored, and how many attempts were made.
///
/// Must be awaited inside a Tokio runtime with the time driver enabled.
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
    let workers = options.concurrency.clamp(1, urls.len());
    let next = AtomicUsize::new(0);

    // Each worker repeatedly claims the next unclaimed URL and processes it to
    // completion (including retries), so at most `workers` attempts run at once.
    let worker = || async {
        let mut done = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(url) = urls.get(i) else { break };
            done.push((i, fetch_with_retries(fetcher, url, &options).await));
        }
        done
    };

    let mut results: Vec<Option<Result<String, FetchFailure>>> =
        (0..urls.len()).map(|_| None).collect();
    for (i, r) in join_all((0..workers).map(|_| worker()).collect())
        .await
        .into_iter()
        .flatten()
    {
        results[i] = Some(r);
    }
    results
        .into_iter()
        .map(|r| r.expect("every URL is claimed by exactly one worker"))
        .collect()
}

async fn fetch_with_retries<F>(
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
            Err(_elapsed) => FailureKind::TimedOut,
        };
        if attempts >= max_attempts {
            return Err(FetchFailure { kind, attempts });
        }
    }
}

/// Polls a small set of futures concurrently on the current task and collects
/// their outputs in order.
async fn join_all<Fut: Future>(futures: Vec<Fut>) -> Vec<Fut::Output> {
    let mut futures: Vec<Pin<Box<Fut>>> = futures.into_iter().map(Box::pin).collect();
    let mut outputs: Vec<Option<Fut::Output>> = futures.iter().map(|_| None).collect();
    poll_fn(|cx| {
        let mut pending = false;
        for (fut, out) in futures.iter_mut().zip(outputs.iter_mut()) {
            if out.is_none() {
                match fut.as_mut().poll(cx) {
                    Poll::Ready(v) => *out = Some(v),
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
        .map(|o| o.expect("all futures completed"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetcher::FetchFuture;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::Duration;

    /// What a fake fetch attempt does.
    #[derive(Clone)]
    enum Step {
        Ok(&'static str),
        Err(&'static str),
        /// Sleep for the given time, then succeed.
        Slow(Duration, &'static str),
    }

    /// Fake fetcher: each URL has a script of steps, one per attempt; the last
    /// step repeats. Tracks attempts and peak concurrency.
    #[derive(Default)]
    struct Fake {
        scripts: HashMap<&'static str, Vec<Step>>,
        delay: Duration,
        state: Mutex<State>,
    }

    #[derive(Default)]
    struct State {
        attempts: HashMap<String, usize>,
        in_flight: usize,
        peak: usize,
    }

    impl Fake {
        fn with(mut self, url: &'static str, steps: Vec<Step>) -> Self {
            self.scripts.insert(url, steps);
            self
        }
        fn attempts(&self, url: &str) -> usize {
            *self.state.lock().unwrap().attempts.get(url).unwrap_or(&0)
        }
        fn peak(&self) -> usize {
            self.state.lock().unwrap().peak
        }
    }

    struct InFlight<'a>(&'a Mutex<State>);
    impl Drop for InFlight<'_> {
        fn drop(&mut self) {
            self.0.lock().unwrap().in_flight -= 1;
        }
    }

    impl Fetcher for Fake {
        fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
            Box::pin(async move {
                let step = {
                    let mut s = self.state.lock().unwrap();
                    s.in_flight += 1;
                    s.peak = s.peak.max(s.in_flight);
                    let n = s.attempts.entry(url.to_string()).or_insert(0);
                    *n += 1;
                    match self.scripts.get(url) {
                        Some(steps) => steps[(*n - 1).min(steps.len() - 1)].clone(),
                        None => Step::Ok("default"),
                    }
                };
                let _guard = InFlight(&self.state);
                tokio::time::sleep(self.delay).await;
                match step {
                    Step::Ok(b) => Ok(b.to_string()),
                    Step::Err(m) => Err(FetchError {
                        message: m.to_string(),
                    }),
                    Step::Slow(d, b) => {
                        tokio::time::sleep(d).await;
                        Ok(b.to_string())
                    }
                }
            })
        }
    }

    fn opts(concurrency: usize, retries: u32, timeout_ms: u64) -> FetchOptions {
        FetchOptions {
            concurrency,
            retries,
            timeout: Duration::from_millis(timeout_ms),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn results_are_in_input_order() {
        // Earlier URLs finish later, so completion order differs from input order.
        let fake = Fake::default()
            .with("a", vec![Step::Slow(Duration::from_millis(30), "A")])
            .with("b", vec![Step::Slow(Duration::from_millis(20), "B")])
            .with("c", vec![Step::Slow(Duration::from_millis(10), "C")]);
        let out = fetch_all(&fake, &["a", "b", "c"], opts(3, 0, 1000)).await;
        assert_eq!(out, vec![Ok("A".into()), Ok("B".into()), Ok("C".into())]);
    }

    #[tokio::test(start_paused = true)]
    async fn empty_input() {
        let fake = Fake::default();
        assert!(fetch_all(&fake, &[], opts(4, 2, 100)).await.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn concurrency_is_bounded() {
        let fake = Fake {
            delay: Duration::from_millis(10),
            ..Default::default()
        };
        let urls: Vec<String> = (0..20).map(|i| format!("u{i}")).collect();
        let urls: Vec<&str> = urls.iter().map(String::as_str).collect();
        let out = fetch_all(&fake, &urls, opts(3, 0, 1000)).await;
        assert_eq!(out.len(), 20);
        assert!(out.iter().all(Result::is_ok));
        assert_eq!(fake.peak(), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn concurrency_bound_includes_retries() {
        let fake = Fake {
            delay: Duration::from_millis(10),
            ..Default::default()
        }
        .with("x", vec![Step::Err("e")])
        .with("y", vec![Step::Err("e")]);
        let out = fetch_all(&fake, &["x", "y", "z", "w"], opts(2, 3, 1000)).await;
        assert!(out[0].is_err() && out[1].is_err());
        assert_eq!(fake.peak(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn zero_concurrency_treated_as_one() {
        let fake = Fake {
            delay: Duration::from_millis(10),
            ..Default::default()
        };
        let out = fetch_all(&fake, &["a", "b", "c"], opts(0, 0, 1000)).await;
        assert!(out.iter().all(Result::is_ok));
        assert_eq!(fake.peak(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn retries_until_success() {
        let fake = Fake::default().with(
            "a",
            vec![
                Step::Err("boom"),
                Step::Slow(Duration::from_secs(5), "late"),
                Step::Ok("ok"),
            ],
        );
        let out = fetch_all(&fake, &["a"], opts(1, 2, 100)).await;
        assert_eq!(out, vec![Ok("ok".into())]);
        assert_eq!(fake.attempts("a"), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn final_fetch_error_reported_with_attempts() {
        let fake = Fake::default().with("a", vec![Step::Err("boom")]);
        let out = fetch_all(&fake, &["a"], opts(1, 2, 100)).await;
        let err = out[0].clone().unwrap_err();
        assert_eq!(
            err,
            FetchFailure {
                kind: FailureKind::Fetch(FetchError {
                    message: "boom".into()
                }),
                attempts: 3,
            }
        );
        assert!(!err.is_timeout());
        assert_eq!(fake.attempts("a"), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn final_timeout_reported_with_attempts() {
        // An error first, then timeouts: the *last* failure determines the kind.
        let fake = Fake::default().with(
            "a",
            vec![
                Step::Err("boom"),
                Step::Slow(Duration::from_secs(10), "late"),
            ],
        );
        let out = fetch_all(&fake, &["a"], opts(1, 1, 50)).await;
        let err = out[0].clone().unwrap_err();
        assert_eq!(
            err,
            FetchFailure {
                kind: FailureKind::TimedOut,
                attempts: 2
            }
        );
        assert!(err.is_timeout());
    }

    #[tokio::test(start_paused = true)]
    async fn no_retries_means_one_attempt() {
        let fake = Fake::default().with("a", vec![Step::Err("boom")]);
        let out = fetch_all(&fake, &["a"], opts(1, 0, 100)).await;
        assert_eq!(out[0].as_ref().unwrap_err().attempts, 1);
        assert_eq!(fake.attempts("a"), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn failures_do_not_affect_other_urls() {
        let fake = Fake::default().with("bad", vec![Step::Err("nope")]);
        let out = fetch_all(&fake, &["good", "bad", "good2"], opts(2, 1, 100)).await;
        assert_eq!(out[0], Ok("default".into()));
        assert!(out[1].is_err());
        assert_eq!(out[2], Ok("default".into()));
    }

    #[tokio::test(start_paused = true)]
    async fn duplicate_urls_each_get_a_result() {
        let fake = Fake::default();
        let out = fetch_all(&fake, &["a", "a", "a"], opts(2, 0, 100)).await;
        assert_eq!(out.len(), 3);
        assert_eq!(fake.attempts("a"), 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn works_on_multi_thread_runtime() {
        let fake = Fake::default().with("bad", vec![Step::Err("e")]);
        let out = fetch_all(&fake, &["a", "bad", "c"], opts(2, 1, 1000)).await;
        assert!(out[0].is_ok() && out[1].is_err() && out[2].is_ok());
    }

    #[test]
    fn failure_display() {
        let t = FetchFailure {
            kind: FailureKind::TimedOut,
            attempts: 1,
        };
        assert_eq!(t.to_string(), "timed out after 1 attempt");
        let e = FetchFailure {
            kind: FailureKind::Fetch(FetchError {
                message: "x".into(),
            }),
            attempts: 3,
        };
        assert_eq!(e.to_string(), "fetch failed: x (after 3 attempts)");
    }
}
