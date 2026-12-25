//! Timing for build phases.

use std::time::{Duration, Instant};

/// A stopwatch that accumulates time across multiple start/stop runs.
///
/// Uses [`Instant`], so measurements are monotonic and unaffected by
/// changes to the system clock.
///
/// # Panics
///
/// Calls must alternate `start`, `stop`, `start`, `stop`, ... beginning with
/// `start`. Calling [`start`](Stopwatch::start) while running, or
/// [`stop`](Stopwatch::stop) while stopped, means the caller has lost track
/// of its own state; this is a bug in the caller, so both panic.
#[derive(Debug, Clone, Default)]
pub struct Stopwatch {
    /// Total time from completed runs.
    accumulated: Duration,
    /// When the current run began, if running.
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
    /// Panics if the stopwatch is already running.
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
    /// Panics if the stopwatch is not running.
    pub fn stop(&mut self) -> Duration {
        let started_at = self
            .started_at
            .take()
            .expect("Stopwatch::stop called while not running");
        let run = started_at.elapsed();
        self.accumulated += run;
        run
    }

    /// Returns the accumulated total, including the current run if running.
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
    use std::thread::sleep;

    const NAP: Duration = Duration::from_millis(20);

    #[test]
    fn new_is_stopped_with_zero_elapsed() {
        let sw = Stopwatch::new();
        assert!(!sw.is_running());
        assert_eq!(sw.elapsed(), Duration::ZERO);
    }

    #[test]
    fn default_matches_new() {
        let sw = Stopwatch::default();
        assert!(!sw.is_running());
        assert_eq!(sw.elapsed(), Duration::ZERO);
    }

    #[test]
    fn start_and_stop_toggle_running() {
        let mut sw = Stopwatch::new();
        sw.start();
        assert!(sw.is_running());
        sw.stop();
        assert!(!sw.is_running());
    }

    #[test]
    fn stop_returns_run_length_and_accumulates_it() {
        let mut sw = Stopwatch::new();
        sw.start();
        sleep(NAP);
        let run = sw.stop();
        assert!(run >= NAP, "run {run:?} shorter than sleep {NAP:?}");
        assert_eq!(sw.elapsed(), run);
    }

    #[test]
    fn elapsed_is_frozen_while_stopped() {
        let mut sw = Stopwatch::new();
        sw.start();
        sw.stop();
        let before = sw.elapsed();
        sleep(NAP);
        assert_eq!(sw.elapsed(), before);
    }

    #[test]
    fn elapsed_includes_current_run() {
        let mut sw = Stopwatch::new();
        sw.start();
        sleep(NAP);
        let mid = sw.elapsed();
        assert!(mid >= NAP);
        assert!(sw.is_running(), "elapsed must not stop the stopwatch");
        sleep(NAP);
        assert!(sw.elapsed() >= mid + NAP);
    }

    #[test]
    fn multiple_runs_accumulate_and_exclude_gaps() {
        let mut sw = Stopwatch::new();

        sw.start();
        sleep(NAP);
        let first = sw.stop();

        // Time while stopped must not be counted.
        sleep(NAP * 3);

        sw.start();
        sleep(NAP);
        let second = sw.stop();

        assert!(first >= NAP);
        assert!(second >= NAP);
        assert_eq!(sw.elapsed(), first + second);
    }

    #[test]
    fn stop_returns_only_the_latest_run() {
        let mut sw = Stopwatch::new();
        sw.start();
        sleep(NAP * 3);
        let first = sw.stop();

        sw.start();
        let second = sw.stop();

        // An immediate start/stop should be far shorter than the first run,
        // proving `stop` returns the run length, not the running total.
        assert!(second < first);
        assert_eq!(sw.elapsed(), first + second);
    }

    #[test]
    #[should_panic(expected = "Stopwatch::stop called while not running")]
    fn stop_on_new_stopwatch_panics() {
        Stopwatch::new().stop();
    }

    #[test]
    #[should_panic(expected = "Stopwatch::stop called while not running")]
    fn double_stop_panics() {
        let mut sw = Stopwatch::new();
        sw.start();
        sw.stop();
        sw.stop();
    }

    #[test]
    #[should_panic(expected = "Stopwatch::start called while already running")]
    fn double_start_panics() {
        let mut sw = Stopwatch::new();
        sw.start();
        sw.start();
    }
}
