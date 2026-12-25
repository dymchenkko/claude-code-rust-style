//! Integration tests for `fetch_all`, driven by a scripted fake fetcher on paused time.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use batchfetch::fetch_all;
use batchfetch::fetcher::{FetchError, FetchFuture, FetchOptions, Fetcher};
use tokio::time::{Instant, sleep};

const TIMEOUT: Duration = Duration::from_secs(1);

/// What one attempt for a URL does.
#[derive(Clone)]
enum Step {
    /// Succeeds with the URL-derived body after the given delay.
    Ok(Duration),
    /// Fails with the given message immediately.
    Err(&'static str),
    /// Never completes within `TIMEOUT`.
    Hang,
}

/// A fake fetcher that plays back a per-URL script of attempts.
///
/// The last step of a script repeats once the script is exhausted. URLs without a script
/// succeed immediately.
#[derive(Default)]
struct Scripted {
    scripts: Mutex<HashMap<String, Vec<Step>>>,
    calls: Mutex<HashMap<String, usize>>,
    in_flight: AtomicUsize,
    max_in_flight: AtomicUsize,
}

impl Scripted {
    fn script(self, url: &str, steps: &[Step]) -> Self {
        self.scripts
            .lock()
            .unwrap()
            .insert(url.to_owned(), steps.to_vec());
        self
    }

    fn calls(&self, url: &str) -> usize {
        self.calls.lock().unwrap().get(url).copied().unwrap_or(0)
    }

    fn next_step(&self, url: &str) -> Step {
        let mut calls = self.calls.lock().unwrap();
        let n = calls.entry(url.to_owned()).or_default();
        *n += 1;
        let scripts = self.scripts.lock().unwrap();
        match scripts.get(url) {
            Some(steps) => steps[(*n - 1).min(steps.len() - 1)].clone(),
            None => Step::Ok(Duration::ZERO),
        }
    }
}

/// Decrements the in-flight counter even when the attempt is cancelled by a timeout.
struct InFlight<'a>(&'a AtomicUsize);

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Fetcher for Scripted {
    fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
        Box::pin(async move {
            let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_in_flight.fetch_max(now, Ordering::SeqCst);
            let _guard = InFlight(&self.in_flight);

            match self.next_step(url) {
                Step::Ok(delay) => {
                    sleep(delay).await;
                    Ok(format!("body:{url}"))
                }
                Step::Err(message) => Err(FetchError {
                    message: message.to_owned(),
                }),
                Step::Hang => {
                    sleep(TIMEOUT * 10).await;
                    Ok("too late".to_owned())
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

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[tokio::test(start_paused = true)]
async fn results_follow_input_order_not_completion_order() {
    let fetcher = Scripted::default()
        .script("slow", &[Step::Ok(ms(300))])
        .script("medium", &[Step::Ok(ms(200))])
        .script("fast", &[Step::Ok(ms(100))]);

    let results = fetch_all(&fetcher, &["slow", "medium", "fast"], options(3, 0)).await;

    let bodies: Vec<_> = results.into_iter().map(Result::unwrap).collect();
    assert_eq!(bodies, ["body:slow", "body:medium", "body:fast"]);
}

#[tokio::test(start_paused = true)]
async fn in_flight_fetches_never_exceed_concurrency() {
    let urls: Vec<String> = (0..10).map(|i| format!("u{i}")).collect();
    let mut fetcher = Scripted::default();
    for url in &urls {
        fetcher = fetcher.script(url, &[Step::Ok(ms(100))]);
    }
    let urls: Vec<&str> = urls.iter().map(String::as_str).collect();

    let start = Instant::now();
    let results = fetch_all(&fetcher, &urls, options(3, 0)).await;

    assert!(results.iter().all(Result::is_ok));
    assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 3);
    // 10 jobs of 100ms through 3 slots need 4 rounds; any slower means slots sat idle.
    assert_eq!(start.elapsed(), ms(400));
}

#[tokio::test(start_paused = true)]
async fn zero_concurrency_runs_one_at_a_time() {
    let fetcher = Scripted::default()
        .script("a", &[Step::Ok(ms(100))])
        .script("b", &[Step::Ok(ms(100))]);

    let results = fetch_all(&fetcher, &["a", "b"], options(0, 0)).await;

    assert!(results.iter().all(Result::is_ok));
    assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn failed_and_timed_out_attempts_are_retried_until_success() {
    let fetcher = Scripted::default().script(
        "flaky",
        &[Step::Err("boom"), Step::Hang, Step::Ok(Duration::ZERO)],
    );

    let results = fetch_all(&fetcher, &["flaky"], options(1, 2)).await;

    assert_eq!(results[0].as_deref().unwrap(), "body:flaky");
    assert_eq!(fetcher.calls("flaky"), 3);
}

#[tokio::test(start_paused = true)]
async fn final_fetch_error_reports_cause_and_attempts() {
    let fetcher = Scripted::default().script("down", &[Step::Hang, Step::Err("503")]);

    let results = fetch_all(&fetcher, &["down"], options(1, 3)).await;

    let err = results[0].as_ref().unwrap_err();
    assert!(err.is_fetch());
    assert!(!err.is_timeout());
    assert_eq!(err.attempts(), 4);
    assert_eq!(err.url(), "down");
    assert_eq!(err.fetch_error().unwrap().message, "503");
    assert!(std::error::Error::source(err).is_some());
    assert_eq!(fetcher.calls("down"), 4);
}

#[tokio::test(start_paused = true)]
async fn final_timeout_is_reported_as_timeout() {
    let fetcher = Scripted::default().script("stuck", &[Step::Err("boom"), Step::Hang]);

    let start = Instant::now();
    let results = fetch_all(&fetcher, &["stuck"], options(1, 2)).await;

    let err = results[0].as_ref().unwrap_err();
    assert!(err.is_timeout());
    assert!(!err.is_fetch());
    assert!(err.fetch_error().is_none());
    assert_eq!(err.attempts(), 3);
    // One immediate error, then two attempts cut off at the limit.
    assert_eq!(start.elapsed(), TIMEOUT * 2);
    // Timed-out attempts were cancelled, not left running.
    assert_eq!(fetcher.in_flight.load(Ordering::SeqCst), 0);
}

#[tokio::test(start_paused = true)]
async fn zero_retries_means_single_attempt() {
    let fetcher = Scripted::default().script("x", &[Step::Err("nope"), Step::Ok(Duration::ZERO)]);

    let results = fetch_all(&fetcher, &["x"], options(1, 0)).await;

    assert_eq!(results[0].as_ref().unwrap_err().attempts(), 1);
    assert_eq!(fetcher.calls("x"), 1);
}

#[tokio::test(start_paused = true)]
async fn failures_do_not_affect_other_urls() {
    let fetcher = Scripted::default()
        .script("bad", &[Step::Err("gone")])
        .script("hang", &[Step::Hang]);

    let results = fetch_all(&fetcher, &["ok1", "bad", "hang", "ok2"], options(2, 1)).await;

    assert_eq!(results.len(), 4);
    assert_eq!(results[0].as_deref().unwrap(), "body:ok1");
    assert!(results[1].as_ref().unwrap_err().is_fetch());
    assert!(results[2].as_ref().unwrap_err().is_timeout());
    assert_eq!(results[3].as_deref().unwrap(), "body:ok2");
}

#[tokio::test(start_paused = true)]
async fn duplicate_urls_each_get_a_result() {
    let fetcher = Scripted::default();

    let results = fetch_all(&fetcher, &["same", "same"], options(2, 0)).await;

    assert_eq!(results.len(), 2);
    assert_eq!(fetcher.calls("same"), 2);
}

#[tokio::test]
async fn empty_input_yields_empty_output() {
    let results = fetch_all(&Scripted::default(), &[], options(4, 3)).await;
    assert!(results.is_empty());
}

#[test]
fn display_names_url_attempts_and_outcome() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    let fetcher = Scripted::default()
        .script("a", &[Step::Err("refused")])
        .script("b", &[Step::Hang]);

    let results = rt.block_on(fetch_all(&fetcher, &["a", "b"], options(2, 1)));

    let fetch_msg = results[0].as_ref().unwrap_err().to_string();
    assert!(
        fetch_msg.contains('a') && fetch_msg.contains("2 attempt") && fetch_msg.contains("refused"),
        "{fetch_msg}"
    );
    let timeout_msg = results[1].as_ref().unwrap_err().to_string();
    assert!(
        timeout_msg.contains("timed out") && timeout_msg.contains("2 attempt"),
        "{timeout_msg}"
    );
}

#[test]
fn future_is_send() {
    fn assert_send<T: Send>(_: &T) {}
    let fetcher = Scripted::default();
    let future = fetch_all(&fetcher, &["a"], options(1, 0));
    assert_send(&future);
}
