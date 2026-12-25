//! Timing for build phases.

use std::time::{Duration, Instant};

/// A stopwatch that accumulates time across multiple start/stop runs.
///
/// Callers must alternate [`start`](Stopwatch::start) and
/// [`stop`](Stopwatch::stop), beginning with `start`. Breaking that order
/// means the caller has lost track of its own state, so it is treated as a
/// bug and panics rather than being silently ignored.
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
#[derive(Debug, Clone, Default)]
pub struct Stopwatch {
    /// Total time from all completed runs.
    accumulated: Duration,
    /// When the current run began, or `None` if the stopwatch is stopped.
    started_at: Option<Instant>,
}

impl Stopwatch {
    /// Creates a stopped stopwatch with zero accumulated time.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a new run.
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

    /// Stops the current run, adds it to the accumulated total, and returns
    /// the length of that run.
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

    /// Returns the accumulated total, including the current run if the
    /// stopwatch is running.
    pub fn elapsed(&self) -> Duration {
        match self.started_at {
            Some(started_at) => self.accumulated + started_at.elapsed(),
            None => self.accumulated,
        }
    }

    /// Returns whether the stopwatch is currently running.
    pub fn is_running(&self) -> bool {
        self.started_at.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::thread;

    const PAUSE: Duration = Duration::from_millis(10);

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
        thread::sleep(PAUSE);
        let run = stopwatch.stop();
        assert!(run >= PAUSE, "run {run:?} shorter than {PAUSE:?}");
        assert_eq!(stopwatch.elapsed(), run);
    }

    #[test]
    fn elapsed_accumulates_across_runs() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        thread::sleep(PAUSE);
        let first = stopwatch.stop();
        stopwatch.start();
        thread::sleep(PAUSE);
        let second = stopwatch.stop();

        assert!(
            second >= PAUSE,
            "second run {second:?} shorter than {PAUSE:?}"
        );
        assert_eq!(stopwatch.elapsed(), first + second);
    }

    #[test]
    fn elapsed_excludes_time_while_stopped() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        let run = stopwatch.stop();
        thread::sleep(PAUSE);
        assert_eq!(stopwatch.elapsed(), run);
    }

    #[test]
    fn elapsed_includes_current_run() {
        let mut stopwatch = Stopwatch::new();
        stopwatch.start();
        let first = stopwatch.stop();
        stopwatch.start();
        thread::sleep(PAUSE);

        let elapsed = stopwatch.elapsed();
        assert!(elapsed >= first + PAUSE);
        assert!(stopwatch.is_running());
        assert!(stopwatch.elapsed() >= elapsed, "elapsed went backwards");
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
