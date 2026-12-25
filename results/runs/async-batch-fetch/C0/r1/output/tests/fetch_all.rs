use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use batchfetch::{FailureKind, FetchError, FetchFuture, FetchOptions, Fetcher, fetch_all};

/// What a single attempt does.
#[derive(Clone)]
enum Step {
    Ok(u64, &'static str),
    Err(u64, &'static str),
    Hang,
}

/// Fake fetcher: each URL has a script of steps, one per attempt (the last repeats).
#[derive(Default)]
struct Fake {
    scripts: HashMap<&'static str, Vec<Step>>,
    calls: Mutex<HashMap<String, usize>>,
    in_flight: AtomicUsize,
    max_in_flight: AtomicUsize,
}

impl Fake {
    fn with(mut self, url: &'static str, steps: Vec<Step>) -> Self {
        self.scripts.insert(url, steps);
        self
    }
    fn calls(&self, url: &str) -> usize {
        *self.calls.lock().unwrap().get(url).unwrap_or(&0)
    }
}

struct InFlight<'a>(&'a Fake);
impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.0.in_flight.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Fetcher for Fake {
    fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
        Box::pin(async move {
            let n = {
                let mut calls = self.calls.lock().unwrap();
                let c = calls.entry(url.to_string()).or_insert(0);
                *c += 1;
                *c
            };
            let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_in_flight.fetch_max(now, Ordering::SeqCst);
            let _guard = InFlight(self);

            let steps = &self.scripts[url];
            match steps[(n - 1).min(steps.len() - 1)].clone() {
                Step::Ok(ms, body) => {
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                    Ok(body.to_string())
                }
                Step::Err(ms, msg) => {
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                    Err(FetchError {
                        message: msg.to_string(),
                    })
                }
                Step::Hang => std::future::pending().await,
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
async fn empty_input() {
    let fake = Fake::default();
    assert!(fetch_all(&fake, &[], opts(4, 0, 100)).await.is_empty());
}

#[tokio::test(start_paused = true)]
async fn preserves_input_order() {
    let fake = Fake::default()
        .with("a", vec![Step::Ok(30, "A")])
        .with("b", vec![Step::Ok(10, "B")])
        .with("c", vec![Step::Ok(20, "C")]);
    let results = fetch_all(&fake, &["a", "b", "c"], opts(3, 0, 1000)).await;
    assert_eq!(
        results,
        vec![Ok("A".into()), Ok("B".into()), Ok("C".into())]
    );
}

#[tokio::test(start_paused = true)]
async fn duplicate_urls_get_separate_results() {
    let fake = Fake::default().with("a", vec![Step::Err(0, "x"), Step::Ok(0, "A")]);
    let results = fetch_all(&fake, &["a", "a"], opts(1, 0, 1000)).await;
    assert!(results[0].is_err());
    assert_eq!(results[1], Ok("A".into()));
}

#[tokio::test(start_paused = true)]
async fn respects_concurrency_limit() {
    let mut fake = Fake::default();
    let urls: Vec<&'static str> = (0..20)
        .map(|i| &*Box::leak(format!("u{i}").into_boxed_str()))
        .collect();
    for u in &urls {
        fake = fake.with(u, vec![Step::Ok(10, "ok")]);
    }
    let start = tokio::time::Instant::now();
    let results = fetch_all(&fake, &urls, opts(3, 0, 1000)).await;
    assert!(results.iter().all(|r| r.is_ok()));
    assert_eq!(fake.max_in_flight.load(Ordering::SeqCst), 3);
    // 20 jobs of 10ms, 3 at a time => 7 rounds.
    assert_eq!(start.elapsed(), Duration::from_millis(70));
}

#[tokio::test(start_paused = true)]
async fn zero_concurrency_treated_as_one() {
    let fake = Fake::default()
        .with("a", vec![Step::Ok(10, "A")])
        .with("b", vec![Step::Ok(10, "B")]);
    let results = fetch_all(&fake, &["a", "b"], opts(0, 0, 1000)).await;
    assert_eq!(results, vec![Ok("A".into()), Ok("B".into())]);
    assert_eq!(fake.max_in_flight.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn retries_until_success() {
    let fake = Fake::default().with(
        "a",
        vec![Step::Err(0, "boom"), Step::Hang, Step::Ok(0, "A")],
    );
    let results = fetch_all(&fake, &["a"], opts(1, 2, 100)).await;
    assert_eq!(results, vec![Ok("A".into())]);
    assert_eq!(fake.calls("a"), 3);
}

#[tokio::test(start_paused = true)]
async fn reports_fetch_error_with_attempts() {
    let fake = Fake::default().with("a", vec![Step::Hang, Step::Err(0, "nope")]);
    let results = fetch_all(&fake, &["a"], opts(1, 1, 100)).await;
    let err = results[0].as_ref().unwrap_err();
    assert_eq!(
        err.kind,
        FailureKind::Fetch(FetchError {
            message: "nope".into()
        })
    );
    assert_eq!(err.attempts, 2);
    assert!(!err.is_timeout());
    assert_eq!(fake.calls("a"), 2);
}

#[tokio::test(start_paused = true)]
async fn reports_timeout_with_attempts() {
    let fake = Fake::default().with("a", vec![Step::Err(0, "first"), Step::Hang]);
    let start = tokio::time::Instant::now();
    let results = fetch_all(&fake, &["a"], opts(1, 3, 100)).await;
    let err = results[0].as_ref().unwrap_err();
    assert_eq!(err.kind, FailureKind::Timeout);
    assert!(err.is_timeout());
    assert_eq!(err.attempts, 4);
    assert_eq!(fake.calls("a"), 4);
    // One immediate error, then three 100ms timeouts.
    assert_eq!(start.elapsed(), Duration::from_millis(300));
}

#[tokio::test(start_paused = true)]
async fn no_retries_means_one_attempt() {
    let fake = Fake::default().with("a", vec![Step::Err(0, "x")]);
    let results = fetch_all(&fake, &["a"], opts(1, 0, 100)).await;
    assert_eq!(results[0].as_ref().unwrap_err().attempts, 1);
    assert_eq!(fake.calls("a"), 1);
}

#[tokio::test(start_paused = true)]
async fn timeout_is_per_attempt_and_slow_success_counts() {
    // 80ms < 100ms timeout: succeeds even though total time across URLs exceeds it.
    let fake = Fake::default()
        .with("a", vec![Step::Ok(80, "A")])
        .with("b", vec![Step::Ok(80, "B")]);
    let results = fetch_all(&fake, &["a", "b"], opts(1, 0, 100)).await;
    assert_eq!(results, vec![Ok("A".into()), Ok("B".into())]);
}

#[tokio::test(start_paused = true)]
async fn mixed_results_and_failures_do_not_block_others() {
    let fake = Fake::default()
        .with("ok", vec![Step::Ok(5, "fine")])
        .with("hang", vec![Step::Hang])
        .with("err", vec![Step::Err(5, "bad")]);
    let results = fetch_all(&fake, &["hang", "ok", "err"], opts(2, 1, 50)).await;
    assert!(results[0].as_ref().unwrap_err().is_timeout());
    assert_eq!(results[1], Ok("fine".into()));
    assert!(matches!(
        results[2].as_ref().unwrap_err().kind,
        FailureKind::Fetch(_)
    ));
    assert_eq!(
        fake.in_flight.load(Ordering::SeqCst),
        0,
        "timed-out attempts are dropped"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn future_is_send_and_spawnable() {
    let fake = std::sync::Arc::new(Fake::default().with("a", vec![Step::Ok(1, "A")]));
    let f = fake.clone();
    let handle = tokio::spawn(async move { fetch_all(&*f, &["a"], opts(2, 0, 1000)).await });
    assert_eq!(handle.await.unwrap(), vec![Ok("A".into())]);
}
