//! Concurrent, retrying batch fetches.

use std::backtrace::Backtrace;
use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;
use std::time::Duration;

use crate::fetcher::{FetchError, FetchOptions, Fetcher};

/// Fetches every URL in `urls` and returns one result per URL, in input order.
///
/// At most `options.concurrency` fetches are in flight at once; a value of `0` is treated as
/// `1`. Each attempt is limited to `options.timeout`. An attempt that fails or times out is
/// retried up to `options.retries` more times, immediately and without backoff. A URL that
/// still fails after its last attempt yields a [`BatchFetchError`] describing the final
/// failure and the number of attempts made.
///
/// All fetches are driven from the task that awaits the returned future, so the fetcher's
/// futures run concurrently but not in parallel. The returned future is `Send` and can be
/// spawned on a multi-threaded runtime.
///
/// Timeouts rely on the Tokio timer, so the returned future must be polled inside a Tokio
/// runtime with the time driver enabled.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use batchfetch::{FetchFuture, FetchOptions, Fetcher, fetch_all};
///
/// struct Echo;
///
/// impl Fetcher for Echo {
///     fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
///         Box::pin(async move { Ok(format!("body of {url}")) })
///     }
/// }
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() {
/// let options = FetchOptions { concurrency: 4, retries: 2, timeout: Duration::from_secs(5) };
/// let results = fetch_all(&Echo, &["a", "b"], options).await;
///
/// assert_eq!(results[0].as_deref().ok(), Some("body of a"));
/// assert_eq!(results[1].as_deref().ok(), Some("body of b"));
/// # }
/// ```
pub async fn fetch_all<F>(
    fetcher: &F,
    urls: &[&str],
    options: FetchOptions,
) -> Vec<Result<String, BatchFetchError>>
where
    F: Fetcher + ?Sized,
{
    let workers = options.concurrency.max(1).min(urls.len());
    let next = AtomicUsize::new(0);

    // A fixed pool of workers pulls URL indices from a shared counter, which bounds the number
    // of in-flight fetches to the number of workers.
    let worker = || async {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(url) = urls.get(index) else {
                return done;
            };
            done.push((index, fetch_with_retries(fetcher, url, options).await));
        }
    };

    // Each worker reports `(index, result)` pairs; every index is claimed exactly once.
    let mut indexed: Vec<_> = join_all((0..workers).map(|_| worker()).collect())
        .await
        .into_iter()
        .flatten()
        .collect();
    indexed.sort_unstable_by_key(|&(index, _)| index);
    indexed.into_iter().map(|(_, result)| result).collect()
}

/// Fetches one URL, retrying failed or timed-out attempts.
async fn fetch_with_retries<F>(
    fetcher: &F,
    url: &str,
    options: FetchOptions,
) -> Result<String, BatchFetchError>
where
    F: Fetcher + ?Sized,
{
    let max_attempts = options.retries.saturating_add(1);
    let mut attempts = 0;
    loop {
        attempts += 1;
        let kind = match tokio::time::timeout(options.timeout, fetcher.fetch(url)).await {
            Ok(Ok(body)) => return Ok(body),
            Ok(Err(error)) => ErrorKind::Fetch(error),
            Err(_elapsed) => ErrorKind::Timeout(options.timeout),
        };
        if attempts >= max_attempts {
            return Err(BatchFetchError::new(url, kind, attempts));
        }
    }
}

/// Polls all `futures` concurrently and returns their outputs in order.
async fn join_all<T: Future>(futures: Vec<T>) -> Vec<T::Output> {
    let mut futures: Vec<Pin<Box<T>>> = futures.into_iter().map(Box::pin).collect();
    let mut outputs: Vec<Option<T::Output>> = futures.iter().map(|_| None).collect();

    poll_fn(|cx| {
        let mut pending = false;
        for (future, output) in futures.iter_mut().zip(outputs.iter_mut()) {
            if output.is_none() {
                match future.as_mut().poll(cx) {
                    Poll::Ready(value) => *output = Some(value),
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
        .map(|output| output.expect("all futures completed"))
        .collect()
}

/// A URL that could not be fetched after all attempts.
///
/// Use [`is_timeout`](Self::is_timeout) and [`fetch_error`](Self::fetch_error) to tell
/// whether the final attempt timed out or failed in the fetcher, and
/// [`attempts`](Self::attempts) to see how many attempts were made.
#[derive(Debug)]
pub struct BatchFetchError {
    url: String,
    kind: ErrorKind,
    attempts: u32,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum ErrorKind {
    Timeout(Duration),
    Fetch(FetchError),
}

impl BatchFetchError {
    fn new(url: &str, kind: ErrorKind, attempts: u32) -> Self {
        Self {
            url: url.to_owned(),
            kind,
            attempts,
            backtrace: Backtrace::capture(),
        }
    }

    /// The URL that failed.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Total attempts made for this URL, including the first.
    #[must_use]
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// Returns `true` if the final attempt exceeded the per-attempt timeout.
    #[must_use]
    pub fn is_timeout(&self) -> bool {
        matches!(self.kind, ErrorKind::Timeout(_))
    }

    /// Returns `true` if the final attempt failed with an error from the fetcher.
    #[must_use]
    pub fn is_fetch_error(&self) -> bool {
        matches!(self.kind, ErrorKind::Fetch(_))
    }

    /// The fetcher's error, if the final attempt failed with one.
    #[must_use]
    pub fn fetch_error(&self) -> Option<&FetchError> {
        match &self.kind {
            ErrorKind::Fetch(error) => Some(error),
            ErrorKind::Timeout(_) => None,
        }
    }

    /// The backtrace captured when the error was created.
    ///
    /// Only populated when backtraces are enabled, e.g. via `RUST_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for BatchFetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let attempts = self.attempts;
        let plural = if attempts == 1 { "" } else { "s" };
        match &self.kind {
            ErrorKind::Timeout(limit) => write!(
                f,
                "fetching {} timed out after {limit:?} (gave up after {attempts} attempt{plural})",
                self.url
            ),
            ErrorKind::Fetch(_) => write!(
                f,
                "fetching {} failed (gave up after {attempts} attempt{plural})",
                self.url
            ),
        }
    }
}

impl std::error::Error for BatchFetchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            ErrorKind::Fetch(error) => Some(error),
            ErrorKind::Timeout(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetcher::FetchFuture;
    use std::collections::HashMap;
    use std::error::Error as _;
    use std::sync::Mutex;

    /// What a scripted attempt does.
    #[derive(Clone)]
    enum Step {
        Ok(&'static str),
        Fail(&'static str),
        Hang,
    }

    /// A fake fetcher that plays back a script per URL and records concurrency.
    #[derive(Default)]
    struct FakeFetcher {
        scripts: Mutex<HashMap<String, Vec<Step>>>,
        calls: Mutex<HashMap<String, u32>>,
        delay: Duration,
        in_flight: AtomicUsize,
        max_in_flight: AtomicUsize,
    }

    impl FakeFetcher {
        fn with_delay(delay: Duration) -> Self {
            Self {
                delay,
                ..Self::default()
            }
        }

        fn script(self, url: &str, steps: &[Step]) -> Self {
            self.scripts
                .lock()
                .unwrap()
                .insert(url.to_owned(), steps.to_vec());
            self
        }

        fn calls(&self, url: &str) -> u32 {
            self.calls.lock().unwrap().get(url).copied().unwrap_or(0)
        }
    }

    impl Fetcher for FakeFetcher {
        fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
            Box::pin(async move {
                // Decrements on drop, so timed-out (cancelled) attempts are counted correctly.
                struct InFlight<'a>(&'a AtomicUsize);
                impl Drop for InFlight<'_> {
                    fn drop(&mut self) {
                        self.0.fetch_sub(1, Ordering::SeqCst);
                    }
                }
                let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                let _guard = InFlight(&self.in_flight);
                self.max_in_flight.fetch_max(now, Ordering::SeqCst);
                *self
                    .calls
                    .lock()
                    .unwrap()
                    .entry(url.to_owned())
                    .or_default() += 1;

                let step = {
                    let mut scripts = self.scripts.lock().unwrap();
                    match scripts.get_mut(url) {
                        Some(steps) if steps.len() > 1 => steps.remove(0),
                        Some(steps) => steps[0].clone(),
                        None => Step::Ok("default"),
                    }
                };

                tokio::time::sleep(self.delay).await;
                if matches!(step, Step::Hang) {
                    std::future::pending::<()>().await;
                }
                match step {
                    Step::Ok(body) => Ok(format!("{url}:{body}")),
                    Step::Fail(message) => Err(FetchError {
                        message: message.to_owned(),
                    }),
                    Step::Hang => unreachable!(),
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
    async fn returns_bodies_in_input_order() {
        // Earlier URLs finish later, so completion order differs from input order.
        struct Reversed;
        impl Fetcher for Reversed {
            fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
                Box::pin(async move {
                    let n: u64 = url.parse().unwrap();
                    tokio::time::sleep(Duration::from_millis(100 - n)).await;
                    Ok(format!("body {url}"))
                })
            }
        }

        let urls = ["1", "2", "3", "4", "5"];
        let results = fetch_all(&Reversed, &urls, options(5, 0)).await;

        let bodies: Vec<_> = results.into_iter().map(Result::unwrap).collect();
        assert_eq!(bodies, ["body 1", "body 2", "body 3", "body 4", "body 5"]);
    }

    #[tokio::test(start_paused = true)]
    async fn empty_input_yields_empty_output() {
        let fetcher = FakeFetcher::default();
        assert!(fetch_all(&fetcher, &[], options(3, 1)).await.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn limits_in_flight_fetches_to_concurrency() {
        let fetcher = FakeFetcher::with_delay(Duration::from_millis(10));
        let urls: Vec<String> = (0..20).map(|i| format!("u{i}")).collect();
        let urls: Vec<&str> = urls.iter().map(String::as_str).collect();

        let results = fetch_all(&fetcher, &urls, options(3, 0)).await;

        assert!(results.iter().all(Result::is_ok));
        assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn zero_concurrency_is_treated_as_one() {
        let fetcher = FakeFetcher::with_delay(Duration::from_millis(10));

        let results = fetch_all(&fetcher, &["a", "b", "c"], options(0, 0)).await;

        assert!(results.iter().all(Result::is_ok));
        assert_eq!(fetcher.max_in_flight.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn retries_failures_until_success() {
        let fetcher = FakeFetcher::default().script(
            "flaky",
            &[Step::Fail("boom"), Step::Hang, Step::Ok("finally")],
        );

        let results = fetch_all(&fetcher, &["flaky"], options(1, 2)).await;

        assert_eq!(results[0].as_deref().unwrap(), "flaky:finally");
        assert_eq!(fetcher.calls("flaky"), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn reports_final_fetch_error_and_attempts() {
        let fetcher = FakeFetcher::default().script(
            "bad",
            &[Step::Hang, Step::Fail("first"), Step::Fail("last")],
        );

        let results = fetch_all(&fetcher, &["ok", "bad"], options(2, 2)).await;

        assert_eq!(results[0].as_deref().unwrap(), "ok:default");
        let error = results[1].as_ref().unwrap_err();
        assert!(error.is_fetch_error());
        assert!(!error.is_timeout());
        assert_eq!(error.attempts(), 3);
        assert_eq!(error.url(), "bad");
        assert_eq!(error.fetch_error().unwrap().message, "last");
        assert!(error.source().is_some());
        assert_eq!(
            error.to_string(),
            "fetching bad failed (gave up after 3 attempts)"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn reports_final_timeout_and_attempts() {
        let fetcher = FakeFetcher::default().script("slow", &[Step::Fail("first"), Step::Hang]);

        let results = fetch_all(&fetcher, &["slow"], options(1, 1)).await;

        let error = results[0].as_ref().unwrap_err();
        assert!(error.is_timeout());
        assert!(error.fetch_error().is_none());
        assert!(error.source().is_none());
        assert_eq!(error.attempts(), 2);
        assert_eq!(
            error.to_string(),
            "fetching slow timed out after 1s (gave up after 2 attempts)"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn zero_retries_makes_a_single_attempt() {
        let fetcher = FakeFetcher::default().script("bad", &[Step::Fail("nope")]);

        let results = fetch_all(&fetcher, &["bad"], options(1, 0)).await;

        let error = results[0].as_ref().unwrap_err();
        assert_eq!(error.attempts(), 1);
        assert_eq!(fetcher.calls("bad"), 1);
        assert_eq!(
            error.to_string(),
            "fetching bad failed (gave up after 1 attempt)"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn each_attempt_gets_its_own_timeout() {
        // Two attempts of 0.8s each exceed 1s in total but neither exceeds the per-attempt limit.
        let fetcher = FakeFetcher::with_delay(Duration::from_millis(800))
            .script("u", &[Step::Fail("x"), Step::Ok("y")]);

        let results = fetch_all(&fetcher, &["u"], options(1, 1)).await;

        assert_eq!(results[0].as_deref().unwrap(), "u:y");
    }

    #[tokio::test(start_paused = true)]
    async fn accepts_trait_objects() {
        let fetcher: Box<dyn Fetcher> = Box::new(FakeFetcher::default());
        let results = fetch_all(fetcher.as_ref(), &["a"], options(1, 0)).await;
        assert!(results[0].is_ok());
    }

    #[test]
    fn future_and_error_are_send_and_sync() {
        fn assert_send<T: Send>(_: &T) {}
        fn assert_send_sync<T: Send + Sync + 'static>() {}

        let fetcher = FakeFetcher::default();
        let urls = ["a"];
        assert_send(&fetch_all(&fetcher, &urls, options(1, 0)));
        assert_send_sync::<BatchFetchError>();
    }
}
