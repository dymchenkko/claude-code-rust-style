//! Timing for build phases.

use std::time::{Duration, Instant};

/// Accumulates time across start/stop runs.
#[derive(Debug, Clone, Default)]
pub struct Stopwatch {
    total: Duration,
    started: Option<Instant>,
}

impl Stopwatch {
    /// Creates a stopped stopwatch.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a run.
    ///
    /// # Panics
    ///
    /// Panics if already running.
    pub fn start(&mut self) {
        assert!(self.started.is_none(), "Stopwatch::start called while already running");
        self.started = Some(Instant::now());
    }

    /// Ends the current run and returns its length.
    ///
    /// # Panics
    ///
    /// Panics if not running.
    pub fn stop(&mut self) -> Duration {
        let started = self.started.take().expect("Stopwatch::stop called while not running");
        let run = started.elapsed();
        self.total += run;
        run
    }

    /// Accumulated time, including the current run.
    pub fn elapsed(&self) -> Duration {
        self.total + self.started.map_or(Duration::ZERO, |s| s.elapsed())
    }

    /// True between `start` and `stop`.
    pub fn is_running(&self) -> bool {
        self.started.is_some()
    }
}
