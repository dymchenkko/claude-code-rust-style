//! Application metrics.
//!
//! Reference solution following Microsoft's Pragmatic Rust Guidelines: the registry is a
//! cheap-to-clone service handle, and components store their own clone.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Debug, Default)]
struct MetricsRegistryInner {
    counters: Mutex<HashMap<String, u64>>,
}

/// Named counters. Clones share the same counters.
#[derive(Debug, Clone, Default)]
pub struct MetricsRegistry {
    inner: Arc<MetricsRegistryInner>,
}

impl MetricsRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `by` to the counter `name`.
    pub fn increment(&self, name: impl AsRef<str>, by: u64) {
        let mut counters = self.inner.counters.lock().expect("metrics lock poisoned");
        *counters.entry(name.as_ref().to_string()).or_insert(0) += by;
    }

    /// Current value of `name`, or 0.
    pub fn value(&self, name: impl AsRef<str>) -> u64 {
        self.inner.counters.lock().expect("metrics lock poisoned").get(name.as_ref()).copied().unwrap_or(0)
    }
}

/// Records HTTP requests.
#[derive(Debug, Clone)]
pub struct HttpLayer {
    registry: MetricsRegistry,
}

impl HttpLayer {
    /// Creates a layer that records into `registry`.
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self { registry: registry.clone() }
    }

    /// Records one request to `path`.
    pub fn handle_request(&self, path: impl AsRef<str>) {
        self.registry.increment("http.requests", 1);
        self.registry.increment(format!("http.path.{}", path.as_ref()), 1);
    }
}

/// Records background jobs.
#[derive(Debug, Clone)]
pub struct JobRunner {
    registry: MetricsRegistry,
}

impl JobRunner {
    /// Creates a runner that records into `registry`.
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self { registry: registry.clone() }
    }

    /// Records one run of `job_name`.
    pub fn run_job(&self, job_name: impl AsRef<str>) {
        self.registry.increment("jobs.run", 1);
        self.registry.increment(format!("jobs.{}", job_name.as_ref()), 1);
    }
}
