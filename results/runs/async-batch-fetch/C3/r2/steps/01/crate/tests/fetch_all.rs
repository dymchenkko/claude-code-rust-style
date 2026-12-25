//! Integration tests for `fetch_all`.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use batchfetch::fetch_all;
use batchfetch::fetcher::{FetchError, FetchFuture, FetchOptions, Fetcher};

/// What a single fake attempt does.
#[derive(Clone, Copy)]
enum Step {
    /// Succeeds with a body derived from the URL after the given delay.
    Ok(Duration),
    /// Fails with a `FetchError` immediately.
    Fail,
    /// Never completes.
    Hang,
}

/// A fake fetcher that plays back a script of steps per URL.
///
/// Once a URL's script is exhausted its last step repeats. URLs without a
/// script succeed immediately.
#[derive(Default)]
struct Scripted {
    scripts: HashMap<String, Vec<Step>>,
    calls: Mutex<HashMap<String, usize>>,
    in_flight: AtomicUsize,
    max_in_flight: AtomicUsize,
}

impl Scripted {
    fn script(mut self, url: &str, steps: &[Step]) -> Self {
        self.scripts.insert(url.to_owned(), steps.to_vec());
        self
    }

    fn calls(&self, url: &str) -> usize {
        self.calls.lock().unwrap().get(url).copied().unwrap_or(0)
    }
}

/// Decrements the in-flight counter even when the attempt is cancelled.
struct InFlight<'a>(&'a AtomicUsize);

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Fetcher for Scripted {
    fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
        let attempt = {
            let mut calls = self.calls.lock().unwrap();
            let n = calls.entry(url.to_owned()).or_default();
            *n += 1;
            *n - 1
        };
        let step = self
            .scripts
            .get(url)
            .map_or(Step::Ok(Duration::ZERO), |s| s[attempt.min(s.len() - 1)]);
        Box::pin(async move {
            let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_in_flight.fetch_max(now, Ordering::SeqCst);
            let _guard = InFlight(&self.in_flight);
            match step {
                Step::Ok(delay) => {
                    tokio::time::sleep(delay).await;
                    Ok(format!("body:{url}"))
                }
                Step::Fail => Err(FetchError {
                    message: format!("boom #{}", attempt + 1),
                }),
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
async fn results_follow_input_order_despite_completion_order() {
    // Earlier URLs finish later, so completion order is the reverse of input.
    let fetcher = Scripted::default()
        .script("a", &[Step::Ok(Duration::from_millis(300))])
        .script("b", &[Step::Ok(Duration::from_millis(200))])
        .script("c", &[Step::Ok(Duration::from_millis(100))]);

    let results = fetch_all(&fetcher, &["a", "b", "c"], options(3, 0)).await;

    let bodies: Vec<_> = results.into_iter().map(Result::unwrap).collect();
    assert_eq!(bodies, ["body:a", "body:b", "body:c"]);
}

#[tokio::test(start_paused = true)]
async fn empty_input_yields_empty_output() {
    let results = fetch_all(&Scripted::default(), &[], options(4, 3)).await;
    assert!(results.is_empty());
}

#[tokio::test(start_paused = true)]
async fn duplicate_urls_each_get_a_result() {
    let fetcher = Scripted::default();
    let results = fetch_all(&fetcher, &["x", "x"], options(2, 0)).await;
    assert_eq!(results.len(), 2);
    assert_eq!(fetcher.calls("x"), 2);
}

#[tokio::test(start_paused = true)]
async fn concurrency_limit_is_respected_and_reached() {
    let urls: Vec<String> = (0..10).map(|i| format!("u{i}")).collect();
    let mut fetcher = Scripted::default();
    for url in &urls {
        fetcher = fetcher.script(url, &[Step::Ok(Duration::from_millis(50))]);
    }
    let refs: Vec<&str> = urls.iter().map(String::as_str).collect();

    let results = fetch_all(&fetcher, &refs, options(3, 0)).await;

    assert!(results.iter().all(Result::is_ok));
    assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 3);
}

#[tokio::test(start_paused = true)]
async fn zero_concurrency_still_makes_progress_one_at_a_time() {
    let fetcher = Scripted::default()
        .script("a", &[Step::Ok(Duration::from_millis(10))])
        .script("b", &[Step::Ok(Duration::from_millis(10))]);

    let results = fetch_all(&fetcher, &["a", "b"], options(0, 0)).await;

    assert!(results.iter().all(Result::is_ok));
    assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn failed_attempts_are_retried_until_success() {
    let fetcher =
        Scripted::default().script("flaky", &[Step::Fail, Step::Hang, Step::Ok(Duration::ZERO)]);

    let results = fetch_all(&fetcher, &["flaky"], options(1, 2)).await;

    assert_eq!(results[0].as_deref().unwrap(), "body:flaky");
    assert_eq!(fetcher.calls("flaky"), 3);
}

#[tokio::test(start_paused = true)]
async fn final_fetch_error_is_reported_with_attempt_count() {
    let fetcher = Scripted::default().script("bad", &[Step::Hang, Step::Fail]);

    let results = fetch_all(&fetcher, &["bad", "good"], options(2, 3)).await;

    let err = results[0].as_ref().unwrap_err();
    assert!(err.is_fetch());
    assert!(!err.is_timeout());
    assert_eq!(err.attempts(), 4);
    assert_eq!(err.url(), "bad");
    assert_eq!(err.fetch_error().unwrap().message, "boom #4");
    assert_eq!(fetcher.calls("bad"), 4);
    assert!(results[1].is_ok(), "one URL failing must not affect others");
}

#[tokio::test(start_paused = true)]
async fn final_timeout_is_reported_with_attempt_count() {
    let fetcher = Scripted::default().script("slow", &[Step::Fail, Step::Hang]);

    let results = fetch_all(&fetcher, &["slow"], options(1, 1)).await;

    let err = results[0].as_ref().unwrap_err();
    assert!(err.is_timeout());
    assert!(!err.is_fetch());
    assert!(err.fetch_error().is_none());
    assert_eq!(err.attempts(), 2);
}

#[tokio::test(start_paused = true)]
async fn zero_retries_means_a_single_attempt() {
    let fetcher = Scripted::default().script("bad", &[Step::Fail]);

    let results = fetch_all(&fetcher, &["bad"], options(1, 0)).await;

    assert_eq!(results[0].as_ref().unwrap_err().attempts(), 1);
    assert_eq!(fetcher.calls("bad"), 1);
}

#[tokio::test(start_paused = true)]
async fn timeout_applies_per_attempt_not_per_url() {
    // The first attempt burns the full 1s limit, the second takes 0.8s. The
    // URL succeeds after 1.8s total, which a whole-URL limit would forbid.
    let fetcher =
        Scripted::default().script("u", &[Step::Hang, Step::Ok(Duration::from_millis(800))]);
    let start = tokio::time::Instant::now();

    let results = fetch_all(&fetcher, &["u"], options(1, 1)).await;

    assert_eq!(results[0].as_deref().unwrap(), "body:u");
    assert_eq!(start.elapsed(), Duration::from_millis(1800));
}

#[tokio::test(start_paused = true)]
async fn timed_out_attempts_free_their_concurrency_slot() {
    let fetcher = Scripted::default()
        .script("hang", &[Step::Hang])
        .script("next", &[Step::Ok(Duration::ZERO)]);
    let start = tokio::time::Instant::now();

    let results = fetch_all(&fetcher, &["hang", "next"], options(1, 0)).await;

    assert!(results[0].as_ref().unwrap_err().is_timeout());
    assert!(results[1].is_ok());
    assert_eq!(start.elapsed(), Duration::from_secs(1));
    assert_eq!(fetcher.in_flight.load(Ordering::SeqCst), 0);
}

#[test]
fn error_display_names_url_attempts_and_cause() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    let fetcher = Scripted::default()
        .script("e", &[Step::Fail])
        .script("t", &[Step::Hang]);

    let results = rt.block_on(fetch_all(&fetcher, &["e", "t"], options(2, 1)));

    let fetch_msg = results[0].as_ref().unwrap_err().to_string();
    assert!(
        fetch_msg.contains('e') && fetch_msg.contains("2 attempts"),
        "{fetch_msg}"
    );
    assert!(fetch_msg.contains("boom #2"), "{fetch_msg}");
    let timeout_msg = results[1].as_ref().unwrap_err().to_string();
    assert!(timeout_msg.contains("timed out"), "{timeout_msg}");
}

#[test]
fn fetch_all_future_is_send() {
    fn assert_send<T: Send>(_: &T) {}
    let fetcher = Scripted::default();
    let future = fetch_all(&fetcher, &["a"], options(1, 0));
    assert_send(&future);
}
