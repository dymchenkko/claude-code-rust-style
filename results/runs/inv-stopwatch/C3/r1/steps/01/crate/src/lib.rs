//! Timing for build phases.
//!
//! The central type is [`Stopwatch`], which accumulates wall-clock time over
//! one or more start/stop runs. Time is measured with the monotonic
//! [`std::time::Instant`] clock, so results are unaffected by system clock
//! changes.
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
//! With the `test-util` feature enabled, [`Stopwatch::new_mocked`] returns a
//! stopwatch driven by a `MockClock` that only advances when told to, making
//! timing-dependent code deterministic to test.

use std::time::{Duration, Instant};

/// Accumulates elapsed time across alternating start/stop runs.
///
/// A new stopwatch is stopped with zero accumulated time. Callers must
/// alternate [`start`](Self::start) and [`stop`](Self::stop), beginning with
/// `start`; violating this is a programming error and panics.
///
/// # Examples
///
/// ```
/// use stopwatch::Stopwatch;
///
/// let mut sw = Stopwatch::new();
/// sw.start();
/// let first = sw.stop();
/// sw.start();
/// let second = sw.stop();
/// assert_eq!(sw.elapsed(), first + second);
/// ```
#[derive(Debug, Default)]
pub struct Stopwatch {
    clock: Clock,
    accumulated: Duration,
    started_at: Option<Instant>,
}

impl Stopwatch {
    /// Creates a stopped stopwatch with zero accumulated time.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a stopwatch driven by a manually advanced clock, for tests.
    ///
    /// The returned [`MockClock`] controls the time seen by the stopwatch;
    /// time only passes when [`MockClock::advance`] is called.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::time::Duration;
    /// use stopwatch::Stopwatch;
    ///
    /// let (mut sw, clock) = Stopwatch::new_mocked();
    /// sw.start();
    /// clock.advance(Duration::from_secs(3));
    /// assert_eq!(sw.stop(), Duration::from_secs(3));
    /// ```
    #[cfg(feature = "test-util")]
    #[must_use]
    pub fn new_mocked() -> (Self, MockClock) {
        let mock = MockClock::new();
        let sw = Self {
            clock: Clock::Mock(mock.clone()),
            accumulated: Duration::ZERO,
            started_at: None,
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
            self.started_at.is_none(),
            "Stopwatch::start called while already running; start and stop must alternate"
        );
        self.started_at = Some(self.clock.now());
    }

    /// Stops the current run, adds it to the total, and returns its length.
    ///
    /// # Panics
    ///
    /// Panics if the stopwatch is not running.
    pub fn stop(&mut self) -> Duration {
        let started_at = self
            .started_at
            .take()
            .expect("Stopwatch::stop called while not running; start and stop must alternate");
        let run = self.clock.now().saturating_duration_since(started_at);
        self.accumulated += run;
        run
    }

    /// Returns the accumulated time, including the current run if running.
    #[must_use]
    pub fn elapsed(&self) -> Duration {
        match self.started_at {
            Some(started_at) => {
                self.accumulated + self.clock.now().saturating_duration_since(started_at)
            }
            None => self.accumulated,
        }
    }

    /// Returns `true` if a run is in progress.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.started_at.is_some()
    }
}

/// Source of the current time, either the OS monotonic clock or a mock.
#[derive(Debug, Default)]
enum Clock {
    #[default]
    System,
    #[cfg(feature = "test-util")]
    Mock(MockClock),
}

impl Clock {
    fn now(&self) -> Instant {
        match self {
            Self::System => Instant::now(),
            #[cfg(feature = "test-util")]
            Self::Mock(mock) => mock.now(),
        }
    }
}

#[cfg(feature = "test-util")]
pub use mock::MockClock;

#[cfg(feature = "test-util")]
mod mock {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// Manually advanced clock controlling a mocked [`Stopwatch`](crate::Stopwatch).
    ///
    /// Obtained from [`Stopwatch::new_mocked`](crate::Stopwatch::new_mocked).
    /// Clones share the same underlying time.
    #[derive(Debug, Clone)]
    pub struct MockClock {
        inner: Arc<Inner>,
    }

    #[derive(Debug)]
    struct Inner {
        base: Instant,
        offset: Mutex<Duration>,
    }

    impl MockClock {
        pub(crate) fn new() -> Self {
            Self {
                inner: Arc::new(Inner {
                    base: Instant::now(),
                    offset: Mutex::new(Duration::ZERO),
                }),
            }
        }

        /// Moves the clock forward by `by`.
        ///
        /// # Panics
        ///
        /// Panics if the internal lock is poisoned.
        pub fn advance(&self, by: Duration) {
            *self.inner.offset.lock().expect("MockClock lock poisoned") += by;
        }

        pub(crate) fn now(&self) -> Instant {
            self.inner.base + *self.inner.offset.lock().expect("MockClock lock poisoned")
        }
    }
}
