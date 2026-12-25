//! Application metrics.
//!
//! An application creates one [`MetricsRegistry`] at startup and hands it to
//! the components that record activity, such as [`HttpLayer`] and
//! [`JobRunner`]. Counters are later read back from the registry.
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

/// A thread-safe collection of named counters.
///
/// Cloning a `MetricsRegistry` is cheap and yields another handle to the same
/// counters, so components can keep their own handle without borrowing.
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
    /// Counters wrap around on overflow past `u64::MAX`.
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
        // two locks, which `entry` handles.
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
    fn increment_accumulates() {
        let registry = MetricsRegistry::new();

        registry.increment("a", 2);
        registry.increment("a", 3);
        registry.increment("b", 0);

        assert_eq!(registry.value("a"), 5);
        assert_eq!(registry.value("b"), 0);
    }

    #[test]
    fn clones_share_counters() {
        let registry = MetricsRegistry::new();
        let clone = registry.clone();

        clone.increment("a", 1);

        assert_eq!(registry.value("a"), 1);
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
        jobs.run_job("report");
        jobs.run_job("cleanup");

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
    fn concurrent_use_loses_no_increments() {
        const THREADS: u64 = 8;
        const ITERATIONS: u64 = 1_000;

        let registry = MetricsRegistry::new();
        let http = HttpLayer::new(&registry);
        let jobs = JobRunner::new(&registry);

        thread::scope(|scope| {
            for i in 0..THREADS {
                let (registry, http, jobs) = (&registry, &http, &jobs);
                scope.spawn(move || {
                    for _ in 0..ITERATIONS {
                        http.handle_request("/health");
                        jobs.run_job(if i % 2 == 0 { "even" } else { "odd" });
                        registry.increment("direct", 2);
                        // Read while others write.
                        let _ = registry.value("http.requests");
                    }
                });
            }
        });

        assert_eq!(registry.value("http.requests"), THREADS * ITERATIONS);
        assert_eq!(registry.value("http.path./health"), THREADS * ITERATIONS);
        assert_eq!(registry.value("jobs.run"), THREADS * ITERATIONS);
        assert_eq!(registry.value("jobs.even"), THREADS / 2 * ITERATIONS);
        assert_eq!(registry.value("jobs.odd"), THREADS / 2 * ITERATIONS);
        assert_eq!(registry.value("direct"), 2 * THREADS * ITERATIONS);
    }

    #[test]
    fn components_work_on_spawned_threads() {
        let registry = MetricsRegistry::new();
        let http = HttpLayer::new(&registry);
        let jobs = JobRunner::new(&registry);

        let handles = [
            thread::spawn(move || http.handle_request("/health")),
            thread::spawn(move || jobs.run_job("cleanup")),
        ];
        for handle in handles {
            handle.join().unwrap();
        }

        assert_eq!(registry.value("http.path./health"), 1);
        assert_eq!(registry.value("jobs.cleanup"), 1);
    }
}
