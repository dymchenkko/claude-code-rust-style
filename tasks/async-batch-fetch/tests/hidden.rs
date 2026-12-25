use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use batchfetch::fetch_all;
use batchfetch::fetcher::{FetchError, FetchFuture, FetchOptions, Fetcher};

/// Fails each URL `fail_times` times, then succeeds; URLs containing "hang" never finish;
/// URLs containing "broken" always fail. Tracks peak concurrency and attempts.
#[derive(Default)]
struct MockFetcher {
    fail_times: usize,
    attempts: Mutex<HashMap<String, usize>>,
    in_flight: AtomicUsize,
    peak: AtomicUsize,
}

impl Fetcher for MockFetcher {
    fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
        Box::pin(async move {
            let attempt = {
                let mut attempts = self.attempts.lock().expect("lock");
                let n = attempts.entry(url.to_string()).or_insert(0);
                *n += 1;
                *n
            };
            let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.peak.fetch_max(now, Ordering::SeqCst);
            if url.contains("hang") {
                tokio::time::sleep(Duration::from_secs(3_600)).await;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
            self.in_flight.fetch_sub(1, Ordering::SeqCst);
            if url.contains("broken") || attempt <= self.fail_times {
                Err(FetchError { message: format!("attempt {attempt} of {url}") })
            } else {
                Ok(format!("body of {url}"))
            }
        })
    }
}

fn options(concurrency: usize, retries: u32) -> FetchOptions {
    FetchOptions { concurrency, retries, timeout: Duration::from_millis(500) }
}

#[tokio::test]
async fn results_in_input_order() {
    let fetcher = MockFetcher::default();
    let urls = ["a", "b", "c", "d", "e"];
    let results = fetch_all(&fetcher, &urls, options(2, 0)).await;
    let bodies: Vec<String> = results.into_iter().map(|r| r.ok().expect("success")).collect();
    assert_eq!(bodies, urls.iter().map(|u| format!("body of {u}")).collect::<Vec<_>>());
}

#[tokio::test]
async fn respects_concurrency_limit() {
    let fetcher = MockFetcher::default();
    let urls: Vec<String> = (0..12).map(|i| format!("u{i}")).collect();
    let urls: Vec<&str> = urls.iter().map(String::as_str).collect();
    let results = fetch_all(&fetcher, &urls, options(3, 0)).await;
    assert!(results.iter().all(|r| r.is_ok()));
    let peak = fetcher.peak.load(Ordering::SeqCst);
    assert!((1..=3).contains(&peak), "peak concurrency {peak}");
}

#[tokio::test]
async fn retries_then_succeeds() {
    let fetcher = MockFetcher { fail_times: 2, ..MockFetcher::default() };
    let results = fetch_all(&fetcher, &["x"], options(1, 2)).await;
    assert!(results[0].is_ok());
    assert_eq!(fetcher.attempts.lock().expect("lock")["x"], 3);
}

#[tokio::test]
async fn gives_up_after_retries() {
    let fetcher = MockFetcher::default();
    let results = fetch_all(&fetcher, &["broken", "fine"], options(2, 1)).await;
    assert!(results[0].is_err());
    assert!(results[1].is_ok());
    assert_eq!(fetcher.attempts.lock().expect("lock")["broken"], 2);
}

#[tokio::test]
async fn times_out_hanging_fetches() {
    let fetcher = MockFetcher::default();
    let opts = FetchOptions { concurrency: 2, retries: 1, timeout: Duration::from_millis(50) };
    let started = std::time::Instant::now();
    let results = fetch_all(&fetcher, &["hang", "ok"], opts).await;
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(results[0].is_err());
    assert!(results[1].is_ok());
}

#[tokio::test]
async fn empty_input() {
    let fetcher = MockFetcher::default();
    let results = fetch_all(&fetcher, &[], options(4, 0)).await;
    assert!(results.is_empty());
}
