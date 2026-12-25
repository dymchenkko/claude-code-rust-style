use super::*;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use tokio::time::sleep;

/// What a fake fetch attempt does.
#[derive(Clone)]
enum Step {
    Ok(&'static str),
    Err(&'static str),
    /// Sleep, then succeed.
    Slow(Duration, &'static str),
}

/// A fake fetcher scripted per URL by attempt number (the last step repeats).
/// It also records attempt counts and peak concurrency.
struct Fake {
    script: HashMap<&'static str, Vec<Step>>,
    attempts: Mutex<HashMap<String, usize>>,
    in_flight: AtomicUsize,
    peak: AtomicUsize,
}

impl Fake {
    fn new(script: impl IntoIterator<Item = (&'static str, Vec<Step>)>) -> Self {
        Fake {
            script: script.into_iter().collect(),
            attempts: Mutex::default(),
            in_flight: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
        }
    }

    fn attempts(&self, url: &str) -> usize {
        self.attempts.lock().unwrap().get(url).copied().unwrap_or(0)
    }
}

struct InFlight<'a>(&'a AtomicUsize);
impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Fetcher for Fake {
    fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
        Box::pin(async move {
            let n = {
                let mut map = self.attempts.lock().unwrap();
                let n = map.entry(url.to_string()).or_insert(0);
                *n += 1;
                *n
            };
            let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.peak.fetch_max(now, Ordering::SeqCst);
            // Decrement even when the attempt is cancelled by a timeout.
            let _guard = InFlight(&self.in_flight);

            let steps = &self.script[url];
            let step = steps[(n - 1).min(steps.len() - 1)].clone();
            // Yield so concurrent attempts actually overlap.
            sleep(Duration::from_millis(1)).await;
            match step {
                Step::Ok(body) => Ok(body.to_string()),
                Step::Err(msg) => Err(FetchError { message: msg.to_string() }),
                Step::Slow(d, body) => {
                    sleep(d).await;
                    Ok(body.to_string())
                }
            }
        })
    }
}

fn opts(concurrency: usize, retries: u32, timeout_ms: u64) -> FetchOptions {
    FetchOptions { concurrency, retries, timeout: Duration::from_millis(timeout_ms) }
}

const LONG: Duration = Duration::from_secs(60);

#[tokio::test(start_paused = true)]
async fn returns_bodies_in_input_order() {
    // Earlier URLs finish later, so completion order differs from input order.
    let fake = Fake::new([
        ("a", vec![Step::Slow(Duration::from_millis(30), "A")]),
        ("b", vec![Step::Slow(Duration::from_millis(20), "B")]),
        ("c", vec![Step::Ok("C")]),
    ]);
    let got = fetch_all(&fake, &["a", "b", "c"], opts(3, 0, 1000)).await;
    assert_eq!(got, vec![Ok("A".into()), Ok("B".into()), Ok("C".into())]);
}

#[tokio::test(start_paused = true)]
async fn duplicate_urls_get_their_own_results() {
    let fake = Fake::new([("a", vec![Step::Err("x"), Step::Ok("A")])]);
    let got = fetch_all(&fake, &["a", "a"], opts(1, 0, 1000)).await;
    assert!(got[0].is_err());
    assert_eq!(got[1], Ok("A".into()));
}

#[tokio::test(start_paused = true)]
async fn empty_input() {
    let fake = Fake::new([]);
    assert!(fetch_all(&fake, &[], opts(4, 3, 1000)).await.is_empty());
}

#[tokio::test(start_paused = true)]
async fn respects_concurrency_limit() {
    let urls: Vec<&str> = vec!["u"; 20];
    let fake = Fake::new([("u", vec![Step::Slow(Duration::from_millis(10), "ok")])]);
    let got = fetch_all(&fake, &urls, opts(3, 0, 1000)).await;
    assert!(got.iter().all(|r| r.is_ok()));
    assert_eq!(fake.peak.load(Ordering::SeqCst), 3);
}

#[tokio::test(start_paused = true)]
async fn retries_count_against_concurrency_limit() {
    let urls: Vec<&str> = vec!["u"; 10];
    let fake = Fake::new([("u", vec![Step::Err("boom")])]);
    let got = fetch_all(&fake, &urls, opts(2, 3, 1000)).await;
    assert!(got.iter().all(|r| r.as_ref().unwrap_err().attempts == 4));
    assert_eq!(fake.peak.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn zero_concurrency_is_treated_as_one() {
    let urls: Vec<&str> = vec!["u"; 5];
    let fake = Fake::new([("u", vec![Step::Ok("ok")])]);
    let got = fetch_all(&fake, &urls, opts(0, 0, 1000)).await;
    assert!(got.iter().all(|r| r.is_ok()));
    assert_eq!(fake.peak.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn retry_recovers_from_errors() {
    let fake = Fake::new([("a", vec![Step::Err("1"), Step::Err("2"), Step::Ok("A")])]);
    let got = fetch_all(&fake, &["a"], opts(1, 2, 1000)).await;
    assert_eq!(got, vec![Ok("A".into())]);
    assert_eq!(fake.attempts("a"), 3);
}

#[tokio::test(start_paused = true)]
async fn retry_recovers_from_timeout() {
    let fake = Fake::new([("a", vec![Step::Slow(LONG, "late"), Step::Ok("A")])]);
    let got = fetch_all(&fake, &["a"], opts(1, 1, 100)).await;
    assert_eq!(got, vec![Ok("A".into())]);
}

#[tokio::test(start_paused = true)]
async fn reports_fetch_error_after_exhausting_retries() {
    let fake = Fake::new([("a", vec![Step::Err("first"), Step::Err("last")])]);
    let got = fetch_all(&fake, &["a"], opts(1, 1, 1000)).await;
    let err = got[0].clone().unwrap_err();
    assert_eq!(
        err,
        FetchFailure {
            attempts: 2,
            last_error: AttemptError::Fetch(FetchError { message: "last".into() }),
        }
    );
    assert!(!err.is_timeout());
    assert_eq!(fake.attempts("a"), 2);
}

#[tokio::test(start_paused = true)]
async fn reports_timeout_after_exhausting_retries() {
    let fake = Fake::new([("a", vec![Step::Slow(LONG, "never")])]);
    let start = tokio::time::Instant::now();
    let got = fetch_all(&fake, &["a"], opts(1, 2, 100)).await;
    assert_eq!(got, vec![Err(FetchFailure { attempts: 3, last_error: AttemptError::Timeout })]);
    assert!(got[0].as_ref().unwrap_err().is_timeout());
    // Each attempt is individually bounded by the timeout.
    assert_eq!(start.elapsed(), Duration::from_millis(300));
}

#[tokio::test(start_paused = true)]
async fn reports_kind_of_final_attempt_only() {
    let fake = Fake::new([
        ("err_then_timeout", vec![Step::Err("e"), Step::Slow(LONG, "x")]),
        ("timeout_then_err", vec![Step::Slow(LONG, "x"), Step::Err("e")]),
    ]);
    let got = fetch_all(&fake, &["err_then_timeout", "timeout_then_err"], opts(2, 1, 100)).await;
    assert_eq!(got[0], Err(FetchFailure { attempts: 2, last_error: AttemptError::Timeout }));
    assert_eq!(
        got[1],
        Err(FetchFailure {
            attempts: 2,
            last_error: AttemptError::Fetch(FetchError { message: "e".into() }),
        })
    );
}

#[tokio::test(start_paused = true)]
async fn no_retries_means_one_attempt() {
    let fake = Fake::new([("a", vec![Step::Err("e")])]);
    let got = fetch_all(&fake, &["a"], opts(1, 0, 1000)).await;
    assert_eq!(got[0].as_ref().unwrap_err().attempts, 1);
    assert_eq!(fake.attempts("a"), 1);
}

#[tokio::test(start_paused = true)]
async fn failures_do_not_affect_other_urls() {
    let fake = Fake::new([("bad", vec![Step::Err("e")]), ("good", vec![Step::Ok("G")])]);
    let got = fetch_all(&fake, &["bad", "good", "bad"], opts(2, 1, 1000)).await;
    assert!(got[0].is_err());
    assert_eq!(got[1], Ok("G".into()));
    assert!(got[2].is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn future_is_send_and_works_on_multi_thread_runtime() {
    let fake = std::sync::Arc::new(Fake::new([("a", vec![Step::Ok("A")])]));
    let f = fake.clone();
    let got = tokio::spawn(async move { fetch_all(&*f, &["a", "a"], opts(2, 0, 1000)).await })
        .await
        .unwrap();
    assert_eq!(got, vec![Ok("A".into()), Ok("A".into())]);
}

#[test]
fn failure_display() {
    let e = FetchFailure { attempts: 3, last_error: AttemptError::Timeout };
    assert_eq!(e.to_string(), "timed out after 3 attempts");
    let e = FetchFailure {
        attempts: 1,
        last_error: AttemptError::Fetch(FetchError { message: "404".into() }),
    };
    assert_eq!(e.to_string(), "fetch failed: 404 after 1 attempt");
}
