//! Concurrent, retrying batch fetches.

use std::backtrace::Backtrace;
use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;
use std::time::Duration;

use crate::fetcher::{FetchError, FetchOptions, Fetcher};

/// The final failure of a URL in [`fetch_all`], after all attempts were used up.
///
/// Use [`is_timeout`](Self::is_timeout) / [`is_fetch`](Self::is_fetch) to find out what
/// made the *last* attempt fail, and [`attempts`](Self::attempts) to see how many attempts
/// were made in total.
#[derive(Debug)]
pub struct BatchFetchError {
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
    fn new(kind: ErrorKind, attempts: u32) -> Self {
        Self {
            kind,
            attempts,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the last attempt exceeded [`FetchOptions::timeout`].
    #[must_use]
    pub fn is_timeout(&self) -> bool {
        matches!(self.kind, ErrorKind::Timeout(_))
    }

    /// Returns `true` if the last attempt failed with an error from the [`Fetcher`].
    #[must_use]
    pub fn is_fetch(&self) -> bool {
        matches!(self.kind, ErrorKind::Fetch(_))
    }

    /// Returns the fetcher's error if the last attempt failed with one.
    #[must_use]
    pub fn fetch_error(&self) -> Option<&FetchError> {
        match &self.kind {
            ErrorKind::Fetch(e) => Some(e),
            ErrorKind::Timeout(_) => None,
        }
    }

    /// Returns the total number of attempts made for the URL (always at least 1).
    #[must_use]
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if enabled through `RUST_BACKTRACE` /
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for BatchFetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let plural = if self.attempts == 1 { "" } else { "s" };
        match &self.kind {
            ErrorKind::Timeout(limit) => write!(
                f,
                "timed out after {limit:?} (gave up after {} attempt{plural})",
                self.attempts
            ),
            ErrorKind::Fetch(e) => {
                write!(f, "{e} (gave up after {} attempt{plural})", self.attempts)
            }
        }
    }
}

impl std::error::Error for BatchFetchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            ErrorKind::Fetch(e) => Some(e),
            ErrorKind::Timeout(_) => None,
        }
    }
}

/// Fetches every URL in `urls` and returns one result per URL, in input order.
///
/// - At most `options.concurrency` fetches are in flight at once; a value of `0` is
///   treated as `1`.
/// - Each attempt is limited to `options.timeout`. An attempt that fails or times out is
///   retried immediately (no backoff), up to `options.retries` extra attempts per URL.
///   A timed-out attempt's future is dropped, cancelling it.
///
/// All fetches run on the calling task; nothing is spawned, so `fetcher` only needs to
/// be borrowed for the duration of the call.
///
/// # Errors
///
/// This function itself does not fail. Each element of the returned vector is either the
/// body of the URL or a [`BatchFetchError`] describing the last failed attempt and how
/// many attempts were made.
///
/// # Panics
///
/// Must be awaited inside a Tokio runtime with the time driver enabled; otherwise the
/// per-attempt timeout panics. Panics from the fetcher propagate to the caller.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use batchfetch::fetch_all;
/// use batchfetch::fetcher::{FetchFuture, FetchOptions, Fetcher};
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
/// assert_eq!(results[0].as_deref().unwrap(), "body of a");
/// assert_eq!(results[1].as_deref().unwrap(), "body of b");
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
    let workers = options.concurrency.clamp(1, urls.len().max(1));
    let next = AtomicUsize::new(0);

    // A fixed pool of workers pulls URL indices from a shared counter, so at most
    // `workers` fetches are ever in flight and finished slots are refilled immediately.
    let worker = || async {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(url) = urls.get(index) else { break };
            done.push((index, fetch_with_retries(fetcher, url, options).await));
        }
        done
    };
    let pool = (0..workers).map(|_| Box::pin(worker())).collect();

    let mut results: Vec<Option<Result<String, BatchFetchError>>> =
        std::iter::repeat_with(|| None).take(urls.len()).collect();
    for (index, result) in join_all(pool).await.into_iter().flatten() {
        results[index] = Some(result);
    }
    results
        .into_iter()
        .map(|r| r.expect("every index is claimed by exactly one worker"))
        .collect()
}

async fn fetch_with_retries<F>(
    fetcher: &F,
    url: &str,
    options: FetchOptions,
) -> Result<String, BatchFetchError>
where
    F: Fetcher + ?Sized,
{
    let max_attempts = options.retries.saturating_add(1);
    let mut attempt = 0;
    loop {
        attempt += 1;
        let kind = match tokio::time::timeout(options.timeout, fetcher.fetch(url)).await {
            Ok(Ok(body)) => return Ok(body),
            Ok(Err(e)) => ErrorKind::Fetch(e),
            Err(_elapsed) => ErrorKind::Timeout(options.timeout),
        };
        if attempt >= max_attempts {
            return Err(BatchFetchError::new(kind, attempt));
        }
    }
}

/// Polls all futures concurrently on the current task and returns their outputs in order.
async fn join_all<Fut: Future>(mut futures: Vec<Pin<Box<Fut>>>) -> Vec<Fut::Output> {
    let mut outputs: Vec<Option<Fut::Output>> = std::iter::repeat_with(|| None)
        .take(futures.len())
        .collect();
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
        .map(|o| o.expect("all futures completed"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetcher::FetchFuture;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// What a fake fetch attempt should do.
    #[derive(Debug, Clone, Copy)]
    enum Step {
        /// Succeed after the given delay.
        Ok(Duration),
        /// Fail after the given delay.
        Fail(Duration),
    }

    /// A fake fetcher that follows a per-URL script of steps (the last step repeats)
    /// and records attempts and peak concurrency.
    #[derive(Debug, Default)]
    struct Scripted {
        scripts: HashMap<String, Vec<Step>>,
        state: Mutex<State>,
    }

    #[derive(Debug, Default)]
    struct State {
        attempts: HashMap<String, u32>,
        in_flight: usize,
        peak: usize,
    }

    impl Scripted {
        fn with(mut self, url: &str, steps: &[Step]) -> Self {
            self.scripts.insert(url.to_owned(), steps.to_vec());
            self
        }

        fn attempts(&self, url: &str) -> u32 {
            self.state
                .lock()
                .unwrap()
                .attempts
                .get(url)
                .copied()
                .unwrap_or(0)
        }

        fn peak(&self) -> usize {
            self.state.lock().unwrap().peak
        }
    }

    /// Decrements the in-flight counter even if the attempt is cancelled by a timeout.
    struct InFlight<'a>(&'a Mutex<State>);

    impl Drop for InFlight<'_> {
        fn drop(&mut self) {
            self.0.lock().unwrap().in_flight -= 1;
        }
    }

    impl Fetcher for Scripted {
        fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
            Box::pin(async move {
                let step = {
                    let mut state = self.state.lock().unwrap();
                    let n = state.attempts.entry(url.to_owned()).or_default();
                    *n += 1;
                    let n = *n as usize;
                    state.in_flight += 1;
                    state.peak = state.peak.max(state.in_flight);
                    let script = &self.scripts[url];
                    script[(n - 1).min(script.len() - 1)]
                };
                let _guard = InFlight(&self.state);
                match step {
                    Step::Ok(delay) => {
                        tokio::time::sleep(delay).await;
                        Ok(format!("body:{url}"))
                    }
                    Step::Fail(delay) => {
                        tokio::time::sleep(delay).await;
                        Err(FetchError {
                            message: format!("boom:{url}"),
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
    async fn results_are_in_input_order() {
        // Later URLs finish first.
        let fetcher = Scripted::default()
            .with("a", &[Step::Ok(30 * MS)])
            .with("b", &[Step::Ok(20 * MS)])
            .with("c", &[Step::Ok(10 * MS)]);
        let results = fetch_all(&fetcher, &["a", "b", "c"], options(3, 0, 1000)).await;
        let bodies: Vec<_> = results.into_iter().map(Result::unwrap).collect();
        assert_eq!(bodies, ["body:a", "body:b", "body:c"]);
    }

    #[tokio::test(start_paused = true)]
    async fn empty_input_yields_empty_output() {
        let results = fetch_all(&Scripted::default(), &[], options(4, 1, 100)).await;
        assert!(results.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn duplicate_urls_each_get_a_result() {
        let fetcher = Scripted::default().with("a", &[Step::Ok(MS)]);
        let results = fetch_all(&fetcher, &["a", "a"], options(2, 0, 100)).await;
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(Result::is_ok));
        assert_eq!(fetcher.attempts("a"), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn concurrency_is_limited() {
        let urls: Vec<String> = (0..10).map(|i| i.to_string()).collect();
        let fetcher = urls
            .iter()
            .fold(Scripted::default(), |f, u| f.with(u, &[Step::Ok(10 * MS)]));
        let refs: Vec<&str> = urls.iter().map(String::as_str).collect();

        let start = tokio::time::Instant::now();
        let results = fetch_all(&fetcher, &refs, options(3, 0, 1000)).await;

        assert!(results.iter().all(Result::is_ok));
        assert_eq!(fetcher.peak(), 3);
        // 10 URLs, 3 at a time, 10ms each => 4 rounds.
        assert_eq!(start.elapsed(), 40 * MS);
    }

    #[tokio::test(start_paused = true)]
    async fn zero_concurrency_is_treated_as_one() {
        let fetcher = Scripted::default()
            .with("a", &[Step::Ok(MS)])
            .with("b", &[Step::Ok(MS)]);
        let results = fetch_all(&fetcher, &["a", "b"], options(0, 0, 100)).await;
        assert!(results.iter().all(Result::is_ok));
        assert_eq!(fetcher.peak(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn retries_until_success() {
        let fetcher =
            Scripted::default().with("a", &[Step::Fail(MS), Step::Ok(500 * MS), Step::Ok(MS)]);
        // Attempt 1 errors, attempt 2 times out, attempt 3 succeeds.
        let results = fetch_all(&fetcher, &["a"], options(1, 2, 100)).await;
        assert_eq!(results[0].as_deref().unwrap(), "body:a");
        assert_eq!(fetcher.attempts("a"), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn final_fetch_error_is_reported() {
        let fetcher = Scripted::default().with("a", &[Step::Ok(500 * MS), Step::Fail(MS)]);
        let results = fetch_all(&fetcher, &["a"], options(1, 2, 100)).await;
        let err = results.into_iter().next().unwrap().unwrap_err();
        assert!(err.is_fetch());
        assert!(!err.is_timeout());
        assert_eq!(err.attempts(), 3);
        assert_eq!(err.fetch_error().unwrap().message, "boom:a");
        assert!(std::error::Error::source(&err).is_some());
        assert_eq!(
            err.to_string(),
            "fetch failed: boom:a (gave up after 3 attempts)"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn final_timeout_is_reported() {
        let fetcher = Scripted::default().with("a", &[Step::Fail(MS), Step::Ok(500 * MS)]);
        let start = tokio::time::Instant::now();
        let results = fetch_all(&fetcher, &["a"], options(1, 1, 100)).await;
        let err = results.into_iter().next().unwrap().unwrap_err();
        assert!(err.is_timeout());
        assert!(!err.is_fetch());
        assert!(err.fetch_error().is_none());
        assert_eq!(err.attempts(), 2);
        // 1ms failure + 100ms timeout; the slow attempt is not awaited to completion.
        assert_eq!(start.elapsed(), 101 * MS);
    }

    #[tokio::test(start_paused = true)]
    async fn zero_retries_means_one_attempt() {
        let fetcher = Scripted::default().with("a", &[Step::Fail(MS)]);
        let results = fetch_all(&fetcher, &["a"], options(1, 0, 100)).await;
        assert_eq!(results[0].as_ref().unwrap_err().attempts(), 1);
        assert_eq!(fetcher.attempts("a"), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn failures_do_not_affect_other_urls() {
        let fetcher = Scripted::default()
            .with("ok", &[Step::Ok(MS)])
            .with("bad", &[Step::Fail(MS)]);
        let results = fetch_all(&fetcher, &["bad", "ok", "bad"], options(2, 1, 100)).await;
        assert!(results[0].is_err());
        assert_eq!(results[1].as_deref().unwrap(), "body:ok");
        assert!(results[2].is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn works_with_dyn_fetcher() {
        let fetcher = Scripted::default().with("a", &[Step::Ok(MS)]);
        let dyn_fetcher: &dyn Fetcher = &fetcher;
        let results = fetch_all(dyn_fetcher, &["a"], options(1, 0, 100)).await;
        assert!(results[0].is_ok());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn future_is_send_and_can_be_spawned() {
        let fetcher = std::sync::Arc::new(Scripted::default().with("a", &[Step::Ok(MS)]));
        let handle = tokio::spawn({
            let fetcher = fetcher.clone();
            async move { fetch_all(&*fetcher, &["a"], options(1, 0, 1000)).await }
        });
        assert!(handle.await.unwrap()[0].is_ok());
    }
}
