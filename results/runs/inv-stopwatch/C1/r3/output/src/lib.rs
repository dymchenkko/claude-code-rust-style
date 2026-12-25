//! Timing for build phases.

use std::time::{Duration, Instant};

/// A stopwatch that adds up the time across one or more start/stop runs.
///
/// Callers must alternate [`start`](Self::start) and [`stop`](Self::stop),
/// beginning with `start`. Getting that order wrong is a bug in the caller,
/// so the stopwatch panics instead of guessing what was meant.
///
/// # Examples
///
/// ```
/// use stopwatch::Stopwatch;
///
/// let mut stopwatch = Stopwatch::new();
/// stopwatch.start();
/// let run = stopwatch.stop();
/// assert_eq!(stopwatch.elapsed(), run);
/// ```
#[derive(Clone, Debug, Default)]
pub struct Stopwatch {
    /// Total time from all completed runs.
    accumulated: Duration,
    /// When the current run started, or `None` if the stopwatch is stopped.
    run_start: Option<Instant>,
}

impl Stopwatch {
    /// Creates a stopped stopwatch with zero accumulated time.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a run.
    ///
    /// # Panics
    ///
    /// Panics if the stopwatch is already running.
    pub fn start(&mut self) {
        assert!(
            self.run_start.is_none(),
            "Stopwatch::start called while already running"
        );
        self.run_start = Some(Instant::now());
    }

    /// Stops the current run, adds it to the accumulated total, and returns
    /// the length of that run.
    ///
    /// # Panics
    ///
    /// Panics if the stopwatch is not running.
    pub fn stop(&mut self) -> Duration {
        let run_start = self
            .run_start
            .take()
            .expect("Stopwatch::stop called while not running");
        let run = run_start.elapsed();
        self.accumulated += run;
        run
    }

    /// Returns the accumulated total, including the current run if the
    /// stopwatch is running.
    pub fn elapsed(&self) -> Duration {
        match self.run_start {
            Some(run_start) => self.accumulated + run_start.elapsed(),
            None => self.accumulated,
        }
    }

    /// Returns whether the stopwatch is running.
    pub fn is_running(&self) -> bool {
        self.run_start.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::thread;

    const NAP: Duration = Duration::from_millis(20);

    #[test]
    fn new_is_stopped_with_zero_elapsed() {
        let stopwatch = Stopwatch::new();
        assert!(!stopwatch.is_running());
        assert_eq!(stopwatch.elapsed(), Duration::ZERO);
    }

    #[test]
    fn start_and_stop_toggle_is_running() {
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
        thread::sleep(NAP);
        let run = stopwatch.stop();
        assert!(run >= NAP);
        assert_eq!(stopwatch.elapsed(), run);
    }

    #[test]
    fn elapsed_accumulates_across_runs() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        thread::sleep(NAP);
        let first = stopwatch.stop();
        stopwatch.start();
        thread::sleep(NAP);
        let second = stopwatch.stop();

        assert!(second >= NAP);
        assert_eq!(stopwatch.elapsed(), first + second);
    }

    #[test]
    fn elapsed_excludes_time_while_stopped() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        let run = stopwatch.stop();
        thread::sleep(NAP);
        assert_eq!(stopwatch.elapsed(), run);
    }

    #[test]
    fn elapsed_includes_current_run() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        let first = stopwatch.stop();
        stopwatch.start();
        thread::sleep(NAP);

        let elapsed = stopwatch.elapsed();
        assert!(elapsed >= first + NAP);
        // Reading `elapsed` must not stop or otherwise disturb the run.
        assert!(stopwatch.is_running());
        let second = stopwatch.stop();
        assert!(second >= NAP);
        assert_eq!(stopwatch.elapsed(), first + second);
    }

    #[test]
    #[should_panic(expected = "already running")]
    fn start_while_running_panics() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        stopwatch.start();
    }

    #[test]
    #[should_panic(expected = "not running")]
    fn stop_on_new_stopwatch_panics() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.stop();
    }

    #[test]
    #[should_panic(expected = "not running")]
    fn stop_twice_panics() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        stopwatch.stop();
        stopwatch.stop();
    }
}
