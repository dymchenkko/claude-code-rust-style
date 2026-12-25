//! Timing for build phases.
//!
//! The [`Stopwatch`] type accumulates wall-clock time over one or more
//! start/stop runs.
//!
//! ```
//! use stopwatch::Stopwatch;
//!
//! let mut sw = Stopwatch::new();
//! sw.start();
//! // ... run a build phase ...
//! let run = sw.stop();
//! assert!(sw.elapsed() >= run);
//! ```

use std::time::{Duration, Instant};

/// Accumulates elapsed time across one or more start/stop runs.
///
/// A stopwatch starts out stopped with zero accumulated time. Calls to
/// [`start`](Self::start) and [`stop`](Self::stop) must alternate, beginning
/// with `start`; violating that order is a bug in the caller and panics.
///
/// Time is measured with [`Instant`], so it is monotonic and unaffected by
/// changes to the system clock.
#[derive(Debug, Clone, Default)]
pub struct Stopwatch {
    /// Total time of all completed runs.
    accumulated: Duration,
    /// When the current run began, if the stopwatch is running.
    started_at: Option<Instant>,
}

impl Stopwatch {
    /// Creates a stopped stopwatch with zero accumulated time.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a new timing run.
    ///
    /// # Panics
    ///
    /// Panics if the stopwatch is already running. Calls to `start` and
    /// [`stop`](Self::stop) must alternate.
    pub fn start(&mut self) {
        self.start_at(Instant::now());
    }

    /// Stops the current run, adds it to the total, and returns its length.
    ///
    /// # Panics
    ///
    /// Panics if the stopwatch is not running. Calls to [`start`](Self::start)
    /// and `stop` must alternate.
    pub fn stop(&mut self) -> Duration {
        self.stop_at(Instant::now())
    }

    /// Returns the accumulated time, including the current run if running.
    #[must_use]
    pub fn elapsed(&self) -> Duration {
        self.elapsed_at(Instant::now())
    }

    /// Returns `true` if the stopwatch is currently running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.started_at.is_some()
    }

    // The `*_at` variants take the current time explicitly so tests can drive
    // the stopwatch with synthetic instants instead of sleeping.

    fn start_at(&mut self, now: Instant) {
        assert!(
            self.started_at.is_none(),
            "Stopwatch::start called while already running"
        );
        self.started_at = Some(now);
    }

    fn stop_at(&mut self, now: Instant) -> Duration {
        let started_at = self
            .started_at
            .take()
            .expect("Stopwatch::stop called while not running");
        let run = now.saturating_duration_since(started_at);
        self.accumulated = self.accumulated.saturating_add(run);
        run
    }

    fn elapsed_at(&self, now: Instant) -> Duration {
        match self.started_at {
            Some(started_at) => self
                .accumulated
                .saturating_add(now.saturating_duration_since(started_at)),
            None => self.accumulated,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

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
    fn stop_returns_length_of_run() {
        let t0 = Instant::now();
        let mut sw = Stopwatch::new();
        sw.start_at(t0);
        assert_eq!(sw.stop_at(t0 + ms(250)), ms(250));
        assert_eq!(sw.elapsed_at(t0 + ms(1000)), ms(250));
    }

    #[test]
    fn runs_accumulate_and_gaps_are_excluded() {
        let t0 = Instant::now();
        let mut sw = Stopwatch::new();

        sw.start_at(t0);
        assert_eq!(sw.stop_at(t0 + ms(100)), ms(100));

        // 400ms gap while stopped is not counted.
        sw.start_at(t0 + ms(500));
        assert_eq!(sw.stop_at(t0 + ms(530)), ms(30));

        assert_eq!(sw.elapsed_at(t0 + ms(10_000)), ms(130));
    }

    #[test]
    fn elapsed_includes_current_run() {
        let t0 = Instant::now();
        let mut sw = Stopwatch::new();
        sw.start_at(t0);
        sw.stop_at(t0 + ms(100));
        sw.start_at(t0 + ms(200));

        assert_eq!(sw.elapsed_at(t0 + ms(200)), ms(100));
        assert_eq!(sw.elapsed_at(t0 + ms(250)), ms(150));
        assert!(sw.is_running());
    }

    #[test]
    fn elapsed_does_not_change_state() {
        let t0 = Instant::now();
        let mut sw = Stopwatch::new();
        sw.start_at(t0);
        let _ = sw.elapsed_at(t0 + ms(50));
        assert!(sw.is_running());
        // The run is still measured from the original start.
        assert_eq!(sw.stop_at(t0 + ms(80)), ms(80));
    }

    #[test]
    fn real_clock_measures_nonzero_time() {
        let mut sw = Stopwatch::new();
        sw.start();
        std::thread::sleep(ms(5));
        let run = sw.stop();
        assert!(run >= ms(5));
        assert_eq!(sw.elapsed(), run);
    }

    #[test]
    #[should_panic(expected = "Stopwatch::start called while already running")]
    fn start_while_running_panics() {
        let mut sw = Stopwatch::new();
        sw.start();
        sw.start();
    }

    #[test]
    #[should_panic(expected = "Stopwatch::stop called while not running")]
    fn stop_on_new_stopwatch_panics() {
        let mut sw = Stopwatch::new();
        sw.stop();
    }

    #[test]
    #[should_panic(expected = "Stopwatch::stop called while not running")]
    fn stop_twice_panics() {
        let mut sw = Stopwatch::new();
        sw.start();
        sw.stop();
        sw.stop();
    }

    #[test]
    fn stopwatch_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Stopwatch>();
    }
}
