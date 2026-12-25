//! Timing for build phases.
//!
//! The central type is [`Stopwatch`], which accumulates wall-clock time over
//! one or more start/stop runs. A build tool typically keeps one stopwatch per
//! phase and calls [`Stopwatch::start`] / [`Stopwatch::stop`] around each
//! invocation of that phase.
//!
//! Time is measured with the monotonic [`std::time::Instant`] clock, so results
//! are unaffected by system clock adjustments.
//!
//! # Usage contract
//!
//! Calls must alternate `start`, `stop`, `start`, `stop`, ..., beginning with
//! `start`. Breaking this order means the caller has lost track of the
//! stopwatch's state, which is a programming error; the stopwatch panics
//! rather than guessing what was meant. Use [`Stopwatch::is_running`] if the
//! state is genuinely not known.
//!
//! # Testing
//!
//! With the `test-util` feature enabled, [`Stopwatch::new_mocked`] returns a
//! stopwatch driven by a [`MockClock`] that only advances when told to, which
//! makes timing assertions deterministic.
//!
//! # Examples
//!
//! ```
//! use stopwatch::Stopwatch;
//!
//! let mut watch = Stopwatch::new();
//! watch.start();
//! // ... run a build phase ...
//! let run = watch.stop();
//! assert_eq!(watch.elapsed(), run);
//! ```

use std::time::{Duration, Instant};

/// Accumulates elapsed time across repeated start/stop runs.
///
/// A new stopwatch is stopped and has zero accumulated time. Each
/// [`start`](Self::start) / [`stop`](Self::stop) pair adds the length of that
/// run to the total reported by [`elapsed`](Self::elapsed).
///
/// # Examples
///
/// ```
/// use stopwatch::Stopwatch;
///
/// let mut watch = Stopwatch::new();
/// assert!(!watch.is_running());
///
/// watch.start();
/// assert!(watch.is_running());
/// let first = watch.stop();
///
/// watch.start();
/// let second = watch.stop();
///
/// assert_eq!(watch.elapsed(), first + second);
/// ```
#[derive(Debug, Clone, Default)]
pub struct Stopwatch {
    clock: Clock,
    /// Total of all completed runs.
    accumulated: Duration,
    /// When the current run began; `None` while stopped.
    started_at: Option<Instant>,
}

impl Stopwatch {
    /// Creates a stopped stopwatch with zero accumulated time.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a stopwatch driven by a manually advanced [`MockClock`].
    ///
    /// The returned clock controls the time seen by the stopwatch; time only
    /// passes when [`MockClock::advance`] is called.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::time::Duration;
    /// use stopwatch::Stopwatch;
    ///
    /// let (mut watch, clock) = Stopwatch::new_mocked();
    /// watch.start();
    /// clock.advance(Duration::from_secs(3));
    /// assert_eq!(watch.stop(), Duration::from_secs(3));
    /// ```
    #[cfg(feature = "test-util")]
    #[must_use]
    pub fn new_mocked() -> (Self, MockClock) {
        let clock = MockClock::new();
        let watch = Self {
            clock: Clock::Mock(clock.clone()),
            accumulated: Duration::ZERO,
            started_at: None,
        };
        (watch, clock)
    }

    /// Starts a new run.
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

    /// Returns `true` between a call to [`start`](Self::start) and the following [`stop`](Self::stop).
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.started_at.is_some()
    }
}

/// Source of the current time for a [`Stopwatch`].
#[derive(Debug, Clone, Default)]
enum Clock {
    #[default]
    Native,
    #[cfg(feature = "test-util")]
    Mock(MockClock),
}

impl Clock {
    fn now(&self) -> Instant {
        match self {
            Self::Native => Instant::now(),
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
    /// Clones share the same underlying time, so a stopwatch cloned from a
    /// mocked one is controlled by the same clock.
    #[derive(Debug, Clone)]
    pub struct MockClock {
        now: Arc<Mutex<Instant>>,
    }

    impl MockClock {
        pub(crate) fn new() -> Self {
            Self {
                now: Arc::new(Mutex::new(Instant::now())),
            }
        }

        /// Moves the clock forward by `by`.
        ///
        /// # Panics
        ///
        /// Panics if the resulting instant cannot be represented by the platform.
        pub fn advance(&self, by: Duration) {
            let mut now = self.now.lock().expect("MockClock mutex poisoned");
            *now = now.checked_add(by).unwrap_or_else(|| {
                panic!("MockClock advanced by {by:?} past the representable range")
            });
        }

        pub(crate) fn now(&self) -> Instant {
            *self.now.lock().expect("MockClock mutex poisoned")
        }
    }
}
