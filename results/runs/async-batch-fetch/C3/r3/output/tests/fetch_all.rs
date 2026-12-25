//! Integration tests for `fetch_all`, driven by a scripted fake fetcher.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use batchfetch::fetch_all;
use batchfetch::fetcher::{FetchError, FetchFuture, FetchOptions, Fetcher};

const TIMEOUT: Duration = Duration::from_secs(1);

/// What a single attempt does.
#[derive(Clone, Copy)]
enum Step {
    /// Succeeds after the delay with body `"<url>#<attempt>"`.
    Ok(Duration),
    /// Fails after the delay with message `"<url>#<attempt>"`.
    Fail(Duration),
    /// Never completes.
    Hang,
}

/// Plays back a per-URL script of attempt outcomes and records metrics.
///
/// Once a URL's script is exhausted, its last step repeats.
#[derive(Default)]
struct Scripted {
    scripts: HashMap<String, Vec<Step>>,
    attempts: Mutex<HashMap<String, usize>>,
    in_flight: AtomicUsize,
    max_in_flight: AtomicUsize,
}

impl Scripted {
    fn with(mut self, url: &str, steps: &[Step]) -> Self {
        self.scripts.insert(url.to_owned(), steps.to_vec());
        self
    }

    fn attempts(&self, url: &str) -> usize {
        self.attempts.lock().unwrap().get(url).copied().unwrap_or(0)
    }
}

/// Decrements the in-flight counter even when an attempt is cancelled by a timeout.
struct InFlight<'a>(&'a AtomicUsize);

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Fetcher for Scripted {
    fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
        let attempt = {
            let mut attempts = self.attempts.lock().unwrap();
            let n = attempts.entry(url.to_owned()).or_default();
            *n += 1;
            *n
        };
        let script = &self.scripts[url];
        let step = script[(attempt - 1).min(script.len() - 1)];
        Box::pin(async move {
            let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_in_flight.fetch_max(now, Ordering::SeqCst);
            let _guard = InFlight(&self.in_flight);
            let tag = format!("{url}#{attempt}");
            match step {
                Step::Ok(delay) => {
                    tokio::time::sleep(delay).await;
                    Ok(tag)
                }
                Step::Fail(delay) => {
                    tokio::time::sleep(delay).await;
                    Err(FetchError { message: tag })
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
        timeout: TIMEOUT,
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[tokio::test(start_paused = true)]
async fn results_follow_input_order_not_completion_order() {
    let fetcher = Scripted::default()
        .with("slow", &[Step::Ok(ms(300))])
        .with("medium", &[Step::Ok(ms(200))])
        .with("fast", &[Step::Ok(ms(100))]);

    let results = fetch_all(&fetcher, &["slow", "medium", "fast"], options(3, 0)).await;

    let bodies: Vec<_> = results.into_iter().map(Result::unwrap).collect();
    assert_eq!(bodies, ["slow#1", "medium#1", "fast#1"]);
}

#[tokio::test(start_paused = true)]
async fn empty_input_yields_empty_output() {
    let results = fetch_all(&Scripted::default(), &[], options(4, 3)).await;
    assert!(results.is_empty());
}

#[tokio::test(start_paused = true)]
async fn in_flight_fetches_never_exceed_concurrency() {
    let urls: Vec<String> = (0..10).map(|i| format!("u{i}")).collect();
    let urls: Vec<&str> = urls.iter().map(String::as_str).collect();
    let fetcher = urls.iter().fold(Scripted::default(), |f, url| {
        f.with(url, &[Step::Fail(ms(50)), Step::Ok(ms(100))])
    });

    let started = tokio::time::Instant::now();
    let results = fetch_all(&fetcher, &urls, options(3, 1)).await;

    assert!(results.iter().all(Result::is_ok));
    assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 3);
    // 10 URLs at 150ms each over 3 slots take 4 rounds; proves fetches did overlap.
    assert_eq!(started.elapsed(), ms(600));
}

#[tokio::test(start_paused = true)]
async fn zero_concurrency_is_treated_as_one() {
    let fetcher = Scripted::default()
        .with("a", &[Step::Ok(ms(10))])
        .with("b", &[Step::Ok(ms(10))]);

    let results = fetch_all(&fetcher, &["a", "b"], options(0, 0)).await;

    assert!(results.iter().all(Result::is_ok));
    assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn failed_and_timed_out_attempts_are_retried_until_success() {
    let fetcher =
        Scripted::default().with("flaky", &[Step::Fail(ms(10)), Step::Hang, Step::Ok(ms(10))]);

    let results = fetch_all(&fetcher, &["flaky"], options(1, 5)).await;

    assert_eq!(results[0].as_deref().unwrap(), "flaky#3");
    assert_eq!(fetcher.attempts("flaky"), 3);
}

#[tokio::test(start_paused = true)]
async fn timeout_applies_per_attempt_not_per_url() {
    // Each attempt takes 80% of the timeout, so the URL as a whole runs well past it.
    let fetcher = Scripted::default().with(
        "u",
        &[Step::Fail(ms(800)), Step::Fail(ms(800)), Step::Ok(ms(800))],
    );

    let results = fetch_all(&fetcher, &["u"], options(1, 2)).await;

    assert_eq!(results[0].as_deref().unwrap(), "u#3");
}

#[tokio::test(start_paused = true)]
async fn exhausted_fetch_errors_report_last_error_and_attempts() {
    let fetcher = Scripted::default().with("bad", &[Step::Fail(ms(10))]);

    let results = fetch_all(&fetcher, &["bad"], options(1, 2)).await;

    let error = results[0].as_ref().unwrap_err();
    assert!(error.is_fetch());
    assert!(!error.is_timeout());
    assert_eq!(error.attempts(), 3);
    assert_eq!(error.url(), "bad");
    assert_eq!(error.fetch_error().unwrap().message, "bad#3");
    assert!(std::error::Error::source(error).is_some());
    assert_eq!(fetcher.attempts("bad"), 3);
}

#[tokio::test(start_paused = true)]
async fn exhausted_timeouts_are_reported_as_timeouts() {
    let fetcher = Scripted::default().with("stuck", &[Step::Hang]);

    let started = tokio::time::Instant::now();
    let results = fetch_all(&fetcher, &["stuck"], options(1, 1)).await;

    let error = results[0].as_ref().unwrap_err();
    assert!(error.is_timeout());
    assert!(!error.is_fetch());
    assert!(error.fetch_error().is_none());
    assert_eq!(error.attempts(), 2);
    assert_eq!(started.elapsed(), TIMEOUT * 2);
    // Timed-out attempts are cancelled, not left running.
    assert_eq!(fetcher.in_flight.load(Ordering::SeqCst), 0);
}

#[tokio::test(start_paused = true)]
async fn failure_kind_reflects_final_attempt() {
    let fetcher = Scripted::default()
        .with("ends_in_error", &[Step::Hang, Step::Fail(ms(10))])
        .with("ends_in_timeout", &[Step::Fail(ms(10)), Step::Hang]);

    let results = fetch_all(
        &fetcher,
        &["ends_in_error", "ends_in_timeout"],
        options(2, 1),
    )
    .await;

    assert!(results[0].as_ref().unwrap_err().is_fetch());
    assert!(results[1].as_ref().unwrap_err().is_timeout());
}

#[tokio::test(start_paused = true)]
async fn zero_retries_means_a_single_attempt() {
    let fetcher = Scripted::default().with("bad", &[Step::Fail(ms(10)), Step::Ok(ms(10))]);

    let results = fetch_all(&fetcher, &["bad"], options(1, 0)).await;

    assert_eq!(results[0].as_ref().unwrap_err().attempts(), 1);
    assert_eq!(fetcher.attempts("bad"), 1);
}

#[tokio::test(start_paused = true)]
async fn one_failing_url_does_not_affect_others() {
    let fetcher = Scripted::default()
        .with("good", &[Step::Ok(ms(10))])
        .with("bad", &[Step::Fail(ms(10))])
        .with("stuck", &[Step::Hang]);

    let results = fetch_all(&fetcher, &["good", "bad", "stuck", "good"], options(2, 0)).await;

    assert_eq!(results[0].as_deref().unwrap(), "good#1");
    assert!(results[1].as_ref().unwrap_err().is_fetch());
    assert!(results[2].as_ref().unwrap_err().is_timeout());
    assert_eq!(results[3].as_deref().unwrap(), "good#2");
}

#[tokio::test(start_paused = true)]
async fn error_display_names_url_kind_and_attempts() {
    let fetcher = Scripted::default()
        .with("bad", &[Step::Fail(ms(10))])
        .with("stuck", &[Step::Hang]);

    let results = fetch_all(&fetcher, &["bad", "stuck"], options(2, 1)).await;

    let fetch = results[0].as_ref().unwrap_err().to_string();
    assert!(
        fetch.starts_with("fetching bad failed after 2 attempts: fetch failed: bad#2"),
        "{fetch}"
    );
    let timeout = results[1].as_ref().unwrap_err().to_string();
    assert!(
        timeout.starts_with("fetching stuck timed out after 2 attempts"),
        "{timeout}"
    );
}

#[test]
fn future_is_send_for_generic_and_dyn_fetchers() {
    fn assert_send<T: Send>(_: T) {}
    let fetcher = Scripted::default();
    let dyn_fetcher: &dyn Fetcher = &fetcher;
    assert_send(fetch_all(&fetcher, &[], options(1, 0)));
    assert_send(fetch_all(dyn_fetcher, &[], options(1, 0)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn works_when_spawned_on_multi_thread_runtime() {
    let handle = tokio::spawn(async {
        let fetcher = Scripted::default().with("a", &[Step::Ok(ms(1))]);
        fetch_all(&fetcher, &["a"], options(2, 0)).await
    });
    let results = handle.await.unwrap();
    assert_eq!(results[0].as_deref().unwrap(), "a#1");
}
