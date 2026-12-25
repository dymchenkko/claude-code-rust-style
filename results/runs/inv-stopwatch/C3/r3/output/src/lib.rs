//! Timing for build phases.
//!
//! The main type is [`Stopwatch`], which accumulates wall-clock time over any
//! number of start/stop runs. Time is measured with the monotonic
//! [`std::time::Instant`] clock, so results are unaffected by changes to the
//! system time.
//!
//! # Examples
//!
//! ```
//! use stopwatch::Stopwatch;
//!
//! let mut sw = Stopwatch::new();
//! sw.start();
//! // ... run a build phase ...
//! let run = sw.stop();
//! assert_eq!(sw.elapsed(), run);
//! ```
//!
//! # Testing
//!
//! With the `test-util` feature enabled, `Stopwatch::new_mocked` returns a
//! stopwatch driven by a manually advanced `MockClock`, so code that uses a
//! stopwatch can be tested deterministically.

mod clock;

use std::time::{Duration, Instant};

use clock::Clock;

#[cfg(feature = "test-util")]
#[doc(inline)]
pub use clock::MockClock;

/// Accumulates elapsed time across one or more start/stop runs.
///
/// A stopwatch starts out stopped with zero accumulated time. Callers must
/// alternate [`start`](Self::start) and [`stop`](Self::stop), beginning with
/// `start`; breaking that order is a programming error and panics.
///
/// # Examples
///
/// ```
/// use stopwatch::Stopwatch;
///
/// let mut sw = Stopwatch::new();
/// for _ in 0..3 {
///     sw.start();
///     // ... timed work ...
///     sw.stop();
/// }
/// assert!(!sw.is_running());
/// ```
#[derive(Debug, Clone, Default)]
pub struct Stopwatch {
    clock: Clock,
    /// Total of all completed runs.
    accumulated: Duration,
    /// Start of the current run, if running.
    started: Option<Instant>,
}

impl Stopwatch {
    /// Creates a stopped stopwatch with zero accumulated time.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a stopwatch driven by a mock clock, returning both.
    ///
    /// Time only passes for the stopwatch when [`MockClock::advance`] is
    /// called on the returned clock (or one of its clones).
    ///
    /// # Examples
    ///
    /// ```
    /// use std::time::Duration;
    /// use stopwatch::Stopwatch;
    ///
    /// let (mut sw, clock) = Stopwatch::new_mocked();
    /// sw.start();
    /// clock.advance(Duration::from_secs(2));
    /// assert_eq!(sw.stop(), Duration::from_secs(2));
    /// ```
    #[cfg(feature = "test-util")]
    #[must_use]
    pub fn new_mocked() -> (Self, MockClock) {
        let mock = MockClock::new();
        let sw = Self {
            clock: Clock::Mocked(mock.clone()),
            accumulated: Duration::ZERO,
            started: None,
        };
        (sw, mock)
    }

    /// Starts a new timing run.
    ///
    /// # Panics
    ///
    /// Panics if the stopwatch is already running.
    pub fn start(&mut self) {
        assert!(
            self.started.is_none(),
            "Stopwatch::start called while already running (accumulated: {:?})",
            self.accumulated
        );
        self.started = Some(self.clock.now());
    }

    /// Stops the current run, adds it to the total, and returns its length.
    ///
    /// # Panics
    ///
    /// Panics if the stopwatch is not running.
    pub fn stop(&mut self) -> Duration {
        let started = self.started.take().unwrap_or_else(|| {
            panic!(
                "Stopwatch::stop called while not running (accumulated: {:?})",
                self.accumulated
            )
        });
        let run = self.clock.now().saturating_duration_since(started);
        self.accumulated += run;
        run
    }

    /// Returns the accumulated total, including the current run if running.
    #[must_use]
    pub fn elapsed(&self) -> Duration {
        match self.started {
            Some(started) => self.accumulated + self.clock.now().saturating_duration_since(started),
            None => self.accumulated,
        }
    }

    /// Returns `true` if the stopwatch is currently timing a run.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.started.is_some()
    }
}
