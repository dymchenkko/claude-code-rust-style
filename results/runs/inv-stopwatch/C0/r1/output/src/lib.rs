//! Timing for build phases.

use std::time::{Duration, Instant};

/// Accumulates wall-clock time across one or more start/stop runs.
///
/// Calls must alternate `start` and `stop`, beginning with `start`. Breaking
/// that order means the caller has lost track of the stopwatch's state, which
/// is a bug, so it panics rather than silently producing wrong timings.
#[derive(Debug, Clone, Default)]
pub struct Stopwatch {
    accumulated: Duration,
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
    #[track_caller]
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
    #[track_caller]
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

    /// Returns `true` if the stopwatch is currently timing a run.
    pub fn is_running(&self) -> bool {
        self.started_at.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;

    const NAP: Duration = Duration::from_millis(10);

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
    fn stop_returns_run_length_and_accumulates() {
        let mut sw = Stopwatch::new();
        sw.start();
        sleep(NAP);
        let run = sw.stop();
        assert!(run >= NAP);
        assert_eq!(sw.elapsed(), run);
    }

    #[test]
    fn multiple_runs_accumulate() {
        let mut sw = Stopwatch::new();
        sw.start();
        sleep(NAP);
        let first = sw.stop();
        sw.start();
        sleep(NAP);
        let second = sw.stop();
        assert!(second >= NAP);
        assert_eq!(sw.elapsed(), first + second);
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
        let first = sw.stop();
        sw.start();
        sleep(NAP);
        let mid = sw.elapsed();
        assert!(mid >= first + NAP);
        let second = sw.stop();
        // A running reading never exceeds the final total.
        assert!(mid <= first + second);
    }

    #[test]
    #[should_panic(expected = "not running")]
    fn stop_without_start_panics() {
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
