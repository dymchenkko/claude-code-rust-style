//! Time source for [`Stopwatch`](crate::Stopwatch), optionally mockable.

use std::time::Instant;

#[cfg(feature = "test-util")]
pub use mock::MockClock;

/// Dispatches time queries to the OS or, in tests, to a mock clock.
#[derive(Debug, Clone, Default)]
pub(crate) enum Clock {
    #[default]
    Native,
    #[cfg(feature = "test-util")]
    Mocked(MockClock),
}

impl Clock {
    pub(crate) fn now(&self) -> Instant {
        match self {
            Self::Native => Instant::now(),
            #[cfg(feature = "test-util")]
            Self::Mocked(mock) => mock.now(),
        }
    }
}

#[cfg(feature = "test-util")]
mod mock {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// Manually advanced clock for deterministic stopwatch tests.
    ///
    /// Obtained from [`Stopwatch::new_mocked`](crate::Stopwatch::new_mocked).
    /// Clones share the same underlying time.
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
        /// Panics if the resulting instant cannot be represented.
        pub fn advance(&self, by: Duration) {
            let mut now = self.now.lock().expect("mock clock lock poisoned");
            *now = now
                .checked_add(by)
                .unwrap_or_else(|| panic!("mock clock overflowed advancing by {by:?}"));
        }

        pub(crate) fn now(&self) -> Instant {
            *self.now.lock().expect("mock clock lock poisoned")
        }
    }
}
