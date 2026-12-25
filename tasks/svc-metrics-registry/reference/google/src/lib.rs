//! Application metrics.
//!
//! Reference solution following the Google Rust style guide: components borrow the registry.

use std::collections::HashMap;
use std::sync::Mutex;

/// Named counters.
#[derive(Debug, Default)]
pub struct MetricsRegistry {
    counters: Mutex<HashMap<String, u64>>,
}

impl MetricsRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `by` to the counter `name`.
    pub fn increment(&self, name: &str, by: u64) {
        let mut counters = self.counters.lock().expect("metrics lock poisoned");
        *counters.entry(name.to_string()).or_insert(0) += by;
    }

    /// Current value of `name`, or 0.
    pub fn value(&self, name: &str) -> u64 {
        self.counters.lock().expect("metrics lock poisoned").get(name).copied().unwrap_or(0)
    }
}

/// Records HTTP requests.
#[derive(Debug)]
pub struct HttpLayer<'registry> {
    registry: &'registry MetricsRegistry,
}

impl<'registry> HttpLayer<'registry> {
    /// Creates a layer that records into `registry`.
    pub fn new(registry: &'registry MetricsRegistry) -> Self {
        Self { registry }
    }

    /// Records one request to `path`.
    pub fn handle_request(&self, path: &str) {
        self.registry.increment("http.requests", 1);
        self.registry.increment(&format!("http.path.{path}"), 1);
    }
}

/// Records background jobs.
#[derive(Debug)]
pub struct JobRunner<'registry> {
    registry: &'registry MetricsRegistry,
}

impl<'registry> JobRunner<'registry> {
    /// Creates a runner that records into `registry`.
    pub fn new(registry: &'registry MetricsRegistry) -> Self {
        Self { registry }
    }

    /// Records one run of `job_name`.
    pub fn run_job(&self, job_name: &str) {
        self.registry.increment("jobs.run", 1);
        self.registry.increment(&format!("jobs.{job_name}"), 1);
    }
}
