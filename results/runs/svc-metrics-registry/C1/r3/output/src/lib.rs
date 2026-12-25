//! Application metrics.
//!
//! A [`MetricsRegistry`] holds named counters. Components such as
//! [`HttpLayer`] and [`JobRunner`] record their activity into a registry that
//! the application creates once at startup and reads from later.
//!
//! All types here are thread-safe. A `MetricsRegistry` is a cheap handle to
//! shared state: cloning it, or constructing a component from it, does not
//! copy the counters, so every handle observes the same values.
//!
//! ```
//! use metrics::{HttpLayer, JobRunner, MetricsRegistry};
//!
//! let registry = MetricsRegistry::new();
//! let http = HttpLayer::new(&registry);
//! let jobs = JobRunner::new(&registry);
//!
//! http.handle_request("/health");
//! jobs.run_job("cleanup");
//!
//! assert_eq!(registry.value("http.requests"), 1);
//! assert_eq!(registry.value("http.path./health"), 1);
//! assert_eq!(registry.value("jobs.run"), 1);
//! assert_eq!(registry.value("jobs.cleanup"), 1);
//! ```

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

/// A thread-safe collection of named `u64` counters.
///
/// Cloning a `MetricsRegistry` produces another handle to the same counters.
#[derive(Clone, Debug, Default)]
pub struct MetricsRegistry {
    counters: Arc<RwLock<HashMap<String, AtomicU64>>>,
}

impl MetricsRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `by` to the counter called `name`, creating it at 0 if needed.
    ///
    /// Counters wrap around on overflow.
    pub fn increment(&self, name: &str, by: u64) {
        // Fast path: the counter already exists, so a shared lock suffices.
        {
            let counters = self.counters.read().unwrap_or_else(PoisonError::into_inner);
            if let Some(counter) = counters.get(name) {
                counter.fetch_add(by, Ordering::Relaxed);
                return;
            }
        }
        // Slow path: another thread may have created the counter between the
        // two lock acquisitions, so `entry` is used rather than `insert`.
        let mut counters = self
            .counters
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        counters
            .entry(name.to_owned())
            .or_default()
            .fetch_add(by, Ordering::Relaxed);
    }

    /// Returns the value of the counter called `name`, or 0 if it was never
    /// incremented.
    pub fn value(&self, name: &str) -> u64 {
        let counters = self.counters.read().unwrap_or_else(PoisonError::into_inner);
        counters
            .get(name)
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }
}

/// Records HTTP request activity into a [`MetricsRegistry`].
#[derive(Clone, Debug)]
pub struct HttpLayer {
    registry: MetricsRegistry,
}

impl HttpLayer {
    /// Creates a layer that records into `registry`.
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            registry: registry.clone(),
        }
    }

    /// Records a request for `path`.
    ///
    /// Increments `http.requests` and `http.path.<path>`.
    pub fn handle_request(&self, path: &str) {
        self.registry.increment("http.requests", 1);
        self.registry.increment(&format!("http.path.{path}"), 1);
    }
}

/// Records job activity into a [`MetricsRegistry`].
#[derive(Clone, Debug)]
pub struct JobRunner {
    registry: MetricsRegistry,
}

impl JobRunner {
    /// Creates a runner that records into `registry`.
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            registry: registry.clone(),
        }
    }

    /// Records a run of the job called `job_name`.
    ///
    /// Increments `jobs.run` and `jobs.<job_name>`.
    pub fn run_job(&self, job_name: &str) {
        self.registry.increment("jobs.run", 1);
        self.registry.increment(&format!("jobs.{job_name}"), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::thread;

    #[test]
    fn value_of_unknown_counter_is_zero() {
        let registry = MetricsRegistry::new();
        assert_eq!(registry.value("missing"), 0);
    }

    #[test]
    fn increment_creates_and_accumulates() {
        let registry = MetricsRegistry::new();
        registry.increment("a", 3);
        registry.increment("a", 4);
        registry.increment("b", 0);
        assert_eq!(registry.value("a"), 7);
        assert_eq!(registry.value("b"), 0);
    }

    #[test]
    fn counters_are_independent() {
        let registry = MetricsRegistry::new();
        registry.increment("a", 1);
        registry.increment("b", 2);
        assert_eq!(registry.value("a"), 1);
        assert_eq!(registry.value("b"), 2);
    }

    #[test]
    fn clones_share_counters() {
        let registry = MetricsRegistry::new();
        let clone = registry.clone();
        clone.increment("a", 5);
        assert_eq!(registry.value("a"), 5);
    }

    #[test]
    fn http_layer_records_requests_and_paths() {
        let registry = MetricsRegistry::new();
        let http = HttpLayer::new(&registry);
        http.handle_request("/health");
        http.handle_request("/health");
        http.handle_request("/users");
        assert_eq!(registry.value("http.requests"), 3);
        assert_eq!(registry.value("http.path./health"), 2);
        assert_eq!(registry.value("http.path./users"), 1);
    }

    #[test]
    fn job_runner_records_runs_and_names() {
        let registry = MetricsRegistry::new();
        let jobs = JobRunner::new(&registry);
        jobs.run_job("cleanup");
        jobs.run_job("cleanup");
        jobs.run_job("report");
        assert_eq!(registry.value("jobs.run"), 3);
        assert_eq!(registry.value("jobs.cleanup"), 2);
        assert_eq!(registry.value("jobs.report"), 1);
    }

    #[test]
    fn components_share_one_registry() {
        let registry = MetricsRegistry::new();
        let http = HttpLayer::new(&registry);
        let jobs = JobRunner::new(&registry);
        http.handle_request("/health");
        jobs.run_job("cleanup");
        assert_eq!(registry.value("http.requests"), 1);
        assert_eq!(registry.value("jobs.run"), 1);
    }

    #[test]
    fn components_outlive_original_registry_handle() {
        let registry = MetricsRegistry::new();
        let http = HttpLayer::new(&registry);
        let reader = registry.clone();
        drop(registry);
        http.handle_request("/health");
        assert_eq!(reader.value("http.requests"), 1);
    }

    #[test]
    fn concurrent_use_loses_no_increments() {
        const THREADS: u64 = 8;
        const ITERATIONS: u64 = 1_000;

        let registry = MetricsRegistry::new();
        let http = HttpLayer::new(&registry);
        let jobs = JobRunner::new(&registry);

        let handles: Vec<_> = (0..THREADS)
            .map(|i| {
                let http = http.clone();
                let jobs = jobs.clone();
                let registry = registry.clone();
                thread::spawn(move || {
                    for _ in 0..ITERATIONS {
                        http.handle_request("/health");
                        jobs.run_job("cleanup");
                        // A per-thread name exercises concurrent creation.
                        registry.increment(&format!("thread.{i}"), 1);
                        registry.increment("shared", 2);
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }

        assert_eq!(registry.value("http.requests"), THREADS * ITERATIONS);
        assert_eq!(registry.value("http.path./health"), THREADS * ITERATIONS);
        assert_eq!(registry.value("jobs.run"), THREADS * ITERATIONS);
        assert_eq!(registry.value("jobs.cleanup"), THREADS * ITERATIONS);
        assert_eq!(registry.value("shared"), 2 * THREADS * ITERATIONS);
        for i in 0..THREADS {
            assert_eq!(registry.value(&format!("thread.{i}")), ITERATIONS);
        }
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<MetricsRegistry>();
        assert_send_sync::<HttpLayer>();
        assert_send_sync::<JobRunner>();
    }
}
