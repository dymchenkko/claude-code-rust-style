//! Timing for build phases.
//!
//! The main type is [`Stopwatch`], which accumulates time across one or more
//! start/stop runs.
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

/// Accumulates elapsed wall-clock time across one or more runs.
///
/// A stopwatch is either stopped or running. Calls to [`start`](Self::start)
/// and [`stop`](Self::stop) must alternate, beginning with `start`; anything
/// else is a bug in the caller and panics.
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
///
/// sw.start();
/// let first = sw.stop();
///
/// sw.start();
/// let second = sw.stop();
///
/// assert_eq!(sw.elapsed(), first + second);
/// assert!(!sw.is_running());
/// ```
#[derive(Debug, Clone, Default)]
pub struct Stopwatch {
    /// Total of all completed runs.
    accumulated: Duration,
    /// When the current run began, or `None` if stopped.
    started_at: Option<Instant>,
}

impl Stopwatch {
    /// Creates a stopped stopwatch with zero accumulated time.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            accumulated: Duration::ZERO,
            started_at: None,
        }
    }

    /// Starts a new run.
    ///
    /// # Panics
    ///
    /// Panics if the stopwatch is already running. Callers must alternate
    /// `start` and `stop`; starting twice indicates lost state.
    pub fn start(&mut self) {
        self.start_at(Instant::now());
    }

    /// Stops the current run and returns its length.
    ///
    /// The run's length is also added to the accumulated total reported by
    /// [`elapsed`](Self::elapsed).
    ///
    /// # Panics
    ///
    /// Panics if the stopwatch is not running. Callers must alternate
    /// `start` and `stop`; stopping without a matching start indicates lost
    /// state.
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
    pub const fn is_running(&self) -> bool {
        self.started_at.is_some()
    }

    // The `*_at` variants take the current time explicitly so tests can
    // verify the arithmetic deterministically without sleeping.

    fn start_at(&mut self, now: Instant) {
        assert!(
            self.started_at.is_none(),
            "Stopwatch::start called while already running"
        );
        self.started_at = Some(now);
    }

    fn stop_at(&mut self, now: Instant) -> Duration {
        let Some(started_at) = self.started_at.take() else {
            panic!("Stopwatch::stop called while not running");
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

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn new_is_stopped_and_zero() {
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
        let _ = sw.stop();
        assert!(!sw.is_running());
    }

    #[test]
    fn stop_returns_run_length_and_accumulates() {
        let t0 = Instant::now();
        let mut sw = Stopwatch::new();

        sw.start_at(t0);
        assert_eq!(sw.stop_at(t0 + ms(30)), ms(30));
        assert_eq!(sw.elapsed_at(t0 + ms(1000)), ms(30));

        sw.start_at(t0 + ms(100));
        assert_eq!(sw.stop_at(t0 + ms(150)), ms(50));
        assert_eq!(sw.elapsed_at(t0 + ms(1000)), ms(80));
    }

    #[test]
    fn elapsed_includes_current_run() {
        let t0 = Instant::now();
        let mut sw = Stopwatch::new();

        sw.start_at(t0);
        let _ = sw.stop_at(t0 + ms(10));

        sw.start_at(t0 + ms(20));
        assert_eq!(sw.elapsed_at(t0 + ms(25)), ms(15));
        assert_eq!(sw.elapsed_at(t0 + ms(40)), ms(30));
    }

    #[test]
    fn elapsed_does_not_advance_while_stopped() {
        let t0 = Instant::now();
        let mut sw = Stopwatch::new();
        sw.start_at(t0);
        let _ = sw.stop_at(t0 + ms(5));
        assert_eq!(sw.elapsed_at(t0 + ms(5)), ms(5));
        assert_eq!(sw.elapsed_at(t0 + ms(500)), ms(5));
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
    #[should_panic(expected = "already running")]
    fn start_while_running_panics() {
        let mut sw = Stopwatch::new();
        sw.start();
        sw.start();
    }

    #[test]
    #[should_panic(expected = "not running")]
    fn stop_while_stopped_panics() {
        let mut sw = Stopwatch::new();
        let _ = sw.stop();
    }

    #[test]
    #[should_panic(expected = "not running")]
    fn double_stop_panics() {
        let mut sw = Stopwatch::new();
        sw.start();
        let _ = sw.stop();
        let _ = sw.stop();
    }
}
