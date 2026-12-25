//! Timing for build phases.

use std::time::{Duration, Instant};

/// A stopwatch that accumulates time across multiple start/stop runs.
///
/// Callers must alternate [`start`](Stopwatch::start) and
/// [`stop`](Stopwatch::stop), beginning with `start`. Breaking that pattern
/// indicates a bug in the caller's bookkeeping, so it panics rather than
/// silently producing a wrong total.
#[derive(Debug, Clone, Default)]
pub struct Stopwatch {
    accumulated: Duration,
    /// When the current run began, or `None` if stopped.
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
            "Stopwatch::start called on a stopwatch that is already running"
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
            .expect("Stopwatch::stop called on a stopwatch that is not running");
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

    const TICK: Duration = Duration::from_millis(20);

    #[test]
    fn new_is_stopped_and_zero() {
        let sw = Stopwatch::new();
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
    fn stop_returns_run_length_and_adds_to_total() {
        let mut sw = Stopwatch::new();
        sw.start();
        sleep(TICK);
        let run = sw.stop();
        assert!(run >= TICK);
        assert_eq!(sw.elapsed(), run);
    }

    #[test]
    fn elapsed_is_frozen_while_stopped() {
        let mut sw = Stopwatch::new();
        sw.start();
        sleep(TICK);
        sw.stop();
        let before = sw.elapsed();
        sleep(TICK);
        assert_eq!(sw.elapsed(), before);
    }

    #[test]
    fn accumulates_across_runs() {
        let mut sw = Stopwatch::new();
        sw.start();
        sleep(TICK);
        let first = sw.stop();

        sleep(TICK); // time between runs must not be counted

        sw.start();
        sleep(TICK);
        let second = sw.stop();

        // Each `stop` returns only its own run, not the running total.
        assert!(first >= TICK);
        assert!(second >= TICK);
        assert_eq!(sw.elapsed(), first + second);
    }

    #[test]
    fn elapsed_includes_current_run() {
        let mut sw = Stopwatch::new();
        sw.start();
        sleep(TICK);
        let first = sw.stop();

        sw.start();
        sleep(TICK);
        let mid = sw.elapsed();
        assert!(sw.is_running());
        assert!(mid >= first + TICK);

        let second = sw.stop();
        // The final total is at least what we observed mid-run.
        assert!(sw.elapsed() >= mid);
        assert_eq!(sw.elapsed(), first + second);
    }

    #[test]
    #[should_panic(expected = "not running")]
    fn stop_on_new_stopwatch_panics() {
        Stopwatch::new().stop();
    }

    #[test]
    #[should_panic(expected = "not running")]
    fn double_stop_panics() {
        let mut sw = Stopwatch::new();
        sw.start();
        sw.stop();
        sw.stop();
    }

    #[test]
    #[should_panic(expected = "already running")]
    fn double_start_panics() {
        let mut sw = Stopwatch::new();
        sw.start();
        sw.start();
    }
}
