//! Timing for build phases.
//!
//! This crate provides [`Stopwatch`], an accumulating timer used to measure how
//! long each phase of a build takes. A stopwatch can be started and stopped
//! repeatedly; each run is added to a running total.
//!
//! # Examples
//!
//! ```
//! use stopwatch::Stopwatch;
//!
//! let mut sw = Stopwatch::new();
//! sw.start();
//! // ... do some work ...
//! let run = sw.stop();
//! assert_eq!(sw.elapsed(), run);
//! ```

use std::time::{Duration, Instant};

/// An accumulating timer that can be started and stopped repeatedly.
///
/// A new stopwatch is stopped and has zero accumulated time. Each
/// [`start`](Self::start)/[`stop`](Self::stop) pair adds the length of that run
/// to the total reported by [`elapsed`](Self::elapsed).
///
/// Calls must alternate, beginning with `start`. Calling `start` on a running
/// stopwatch or `stop` on a stopped one is a bug in the calling code and
/// panics.
///
/// Time is measured with [`Instant`], so it is monotonic and unaffected by
/// changes to the system clock.
///
/// # Examples
///
/// ```
/// use stopwatch::Stopwatch;
///
/// let mut sw = Stopwatch::new();
/// for _ in 0..3 {
///     sw.start();
///     // ... do one unit of work ...
///     sw.stop();
/// }
/// assert!(!sw.is_running());
/// let total = sw.elapsed();
/// # let _ = total;
/// ```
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

    /// Starts timing a new run.
    ///
    /// # Panics
    ///
    /// Panics if the stopwatch is already running. This indicates the calling
    /// code has lost track of the stopwatch's state.
    pub fn start(&mut self) {
        self.start_at(Instant::now());
    }

    /// Stops timing, adds the current run to the accumulated total, and
    /// returns the length of that run.
    ///
    /// # Panics
    ///
    /// Panics if the stopwatch is not running. This indicates the calling code
    /// has lost track of the stopwatch's state.
    pub fn stop(&mut self) -> Duration {
        self.stop_at(Instant::now())
    }

    /// Returns the accumulated time of all runs, including the current run if
    /// the stopwatch is running.
    #[must_use]
    pub fn elapsed(&self) -> Duration {
        self.elapsed_at(Instant::now())
    }

    /// Returns `true` if the stopwatch is currently running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.started_at.is_some()
    }

    // The `*_at` variants take the current time explicitly so that the
    // accounting logic can be tested deterministically.

    fn start_at(&mut self, now: Instant) {
        assert!(
            self.started_at.is_none(),
            "Stopwatch::start called on a stopwatch that is already running"
        );
        self.started_at = Some(now);
    }

    fn stop_at(&mut self, now: Instant) -> Duration {
        let Some(started_at) = self.started_at.take() else {
            panic!("Stopwatch::stop called on a stopwatch that is not running");
        };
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
    fn start_and_stop_toggle_is_running() {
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

        // 400ms gap while stopped should not be counted.
        sw.start_at(t0 + ms(500));
        assert_eq!(sw.stop_at(t0 + ms(530)), ms(30));

        assert_eq!(sw.elapsed_at(t0 + ms(10_000)), ms(130));
    }

    #[test]
    fn elapsed_includes_current_run_while_running() {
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
        assert_eq!(sw.stop_at(t0 + ms(80)), ms(80));
    }

    #[test]
    fn real_clock_measures_at_least_sleep_duration() {
        let mut sw = Stopwatch::new();
        sw.start();
        std::thread::sleep(ms(10));
        let run = sw.stop();
        assert!(run >= ms(10), "run was {run:?}");
        assert_eq!(sw.elapsed(), run);
    }

    #[test]
    fn elapsed_is_monotonic_while_running() {
        let mut sw = Stopwatch::new();
        sw.start();
        let a = sw.elapsed();
        let b = sw.elapsed();
        assert!(b >= a);
    }

    #[test]
    #[should_panic(expected = "already running")]
    fn start_while_running_panics() {
        let mut sw = Stopwatch::new();
        sw.start();
        sw.start();
    }

    #[test]
    #[should_panic(expected = "not running")]
    fn stop_on_new_stopwatch_panics() {
        let mut sw = Stopwatch::new();
        sw.stop();
    }

    #[test]
    #[should_panic(expected = "not running")]
    fn stop_twice_panics() {
        let mut sw = Stopwatch::new();
        sw.start();
        sw.stop();
        sw.stop();
    }
}
