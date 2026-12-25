//! Timing for build phases.

use std::time::{Duration, Instant};

/// A stopwatch that accumulates time across multiple start/stop runs.
///
/// Uses [`Instant`], so measurements are monotonic and unaffected by changes
/// to the system clock.
///
/// # Examples
///
/// ```
/// use stopwatch::Stopwatch;
///
/// let mut stopwatch = Stopwatch::new();
/// stopwatch.start();
/// // ... do some work ...
/// let run = stopwatch.stop();
/// assert_eq!(stopwatch.elapsed(), run);
/// ```
#[derive(Debug, Clone, Default)]
pub struct Stopwatch {
    /// Total time from all completed runs.
    accumulated: Duration,
    /// When the current run started, or `None` if the stopwatch is stopped.
    started_at: Option<Instant>,
}

impl Stopwatch {
    /// Creates a stopped stopwatch with zero accumulated time.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts timing a new run.
    ///
    /// # Panics
    ///
    /// Panics if the stopwatch is already running, since that means the
    /// caller has lost track of the stopwatch's state.
    pub fn start(&mut self) {
        assert!(
            self.started_at.is_none(),
            "Stopwatch::start called while already running"
        );
        self.started_at = Some(Instant::now());
    }

    /// Stops timing, adds the current run to the accumulated total, and
    /// returns the length of that run.
    ///
    /// # Panics
    ///
    /// Panics if the stopwatch is not running, since that means the caller
    /// has lost track of the stopwatch's state.
    pub fn stop(&mut self) -> Duration {
        let started_at = self
            .started_at
            .take()
            .expect("Stopwatch::stop called while not running");
        let run = started_at.elapsed();
        self.accumulated += run;
        run
    }

    /// Returns the accumulated total, including the current run if the
    /// stopwatch is running.
    pub fn elapsed(&self) -> Duration {
        match self.started_at {
            Some(started_at) => self.accumulated + started_at.elapsed(),
            None => self.accumulated,
        }
    }

    /// Returns `true` if the stopwatch is currently running.
    pub fn is_running(&self) -> bool {
        self.started_at.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    const SLEEP: Duration = Duration::from_millis(10);

    #[test]
    fn new_is_stopped_with_zero_elapsed() {
        let stopwatch = Stopwatch::new();
        assert!(!stopwatch.is_running());
        assert_eq!(stopwatch.elapsed(), Duration::ZERO);
    }

    #[test]
    fn start_sets_running_and_stop_clears_it() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        assert!(stopwatch.is_running());
        stopwatch.stop();
        assert!(!stopwatch.is_running());
    }

    #[test]
    fn stop_returns_length_of_run() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        thread::sleep(SLEEP);
        let run = stopwatch.stop();
        assert!(run >= SLEEP, "run {run:?} shorter than sleep {SLEEP:?}");
        assert_eq!(stopwatch.elapsed(), run);
    }

    #[test]
    fn elapsed_accumulates_across_runs() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        thread::sleep(SLEEP);
        let first = stopwatch.stop();
        stopwatch.start();
        thread::sleep(SLEEP);
        let second = stopwatch.stop();
        assert!(second >= SLEEP);
        assert_eq!(stopwatch.elapsed(), first + second);
    }

    #[test]
    fn elapsed_does_not_advance_while_stopped() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        stopwatch.stop();
        let before = stopwatch.elapsed();
        thread::sleep(SLEEP);
        assert_eq!(stopwatch.elapsed(), before);
    }

    #[test]
    fn elapsed_includes_current_run_while_running() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        thread::sleep(SLEEP);
        let first = stopwatch.stop();
        stopwatch.start();
        thread::sleep(SLEEP);
        let during = stopwatch.elapsed();
        assert!(during >= first + SLEEP);
        let second = stopwatch.stop();
        assert!(stopwatch.elapsed() >= during);
        assert_eq!(stopwatch.elapsed(), first + second);
    }

    #[test]
    #[should_panic(expected = "Stopwatch::start called while already running")]
    fn start_while_running_panics() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        stopwatch.start();
    }

    #[test]
    #[should_panic(expected = "Stopwatch::stop called while not running")]
    fn stop_on_new_stopwatch_panics() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.stop();
    }

    #[test]
    #[should_panic(expected = "Stopwatch::stop called while not running")]
    fn stop_twice_panics() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        stopwatch.stop();
        stopwatch.stop();
    }
}
