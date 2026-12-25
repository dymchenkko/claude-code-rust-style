//! Application metrics.
//!
//! A [`MetricsRegistry`] holds named counters. Components such as
//! [`HttpLayer`] and [`JobRunner`] are given the registry at startup and
//! record their activity into it; the application reads the counters back
//! from the same registry later.
//!
//! All types are `Send + Sync` and may be shared freely across threads.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

/// A thread-safe collection of named monotonic counters.
///
/// Cloning a `MetricsRegistry` is cheap and yields a handle to the *same*
/// underlying counters, so components can each hold their own handle without
/// borrowing from the application.
///
/// Counters use wrapping arithmetic: incrementing past `u64::MAX` wraps
/// around to zero.
#[derive(Clone, Debug, Default)]
pub struct MetricsRegistry {
    counters: Arc<RwLock<HashMap<String, Arc<AtomicU64>>>>,
}

impl MetricsRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `by` to the counter called `name`, creating it at 0 if needed.
    pub fn increment(&self, name: &str, by: u64) {
        self.counter(name).fetch_add(by, Ordering::Relaxed);
    }

    /// Returns the current value of the counter called `name`.
    ///
    /// Returns 0 if the counter has never been incremented.
    pub fn value(&self, name: &str) -> u64 {
        // Every value stored in the map is a valid counter on its own, so a
        // panic in another thread while holding the lock cannot leave the map
        // in an inconsistent state. It is therefore safe to ignore poisoning.
        let counters = self.counters.read().unwrap_or_else(PoisonError::into_inner);
        counters
            .get(name)
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }

    /// Returns the counter called `name`, creating it if it does not exist.
    fn counter(&self, name: &str) -> Arc<AtomicU64> {
        // Fast path: the counter already exists, so only a shared lock is
        // needed.
        {
            let counters = self.counters.read().unwrap_or_else(PoisonError::into_inner);
            if let Some(counter) = counters.get(name) {
                return Arc::clone(counter);
            }
        }
        // Slow path: another thread may have created the counter between
        // releasing the read lock and acquiring the write lock, so `entry` is
        // used rather than an unconditional insert.
        let mut counters = self
            .counters
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        Arc::clone(counters.entry(name.to_owned()).or_default())
    }
}

/// Records HTTP request metrics into a [`MetricsRegistry`].
#[derive(Clone, Debug)]
pub struct HttpLayer {
    registry: MetricsRegistry,
}

impl HttpLayer {
    /// Total number of requests handled.
    pub const REQUESTS: &'static str = "http.requests";
    /// Prefix of the per-path request counters.
    pub const PATH_PREFIX: &'static str = "http.path.";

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
        self.registry.increment(Self::REQUESTS, 1);
        self.registry
            .increment(&format!("{}{path}", Self::PATH_PREFIX), 1);
    }
}

/// Records background job metrics into a [`MetricsRegistry`].
#[derive(Clone, Debug)]
pub struct JobRunner {
    registry: MetricsRegistry,
}

impl JobRunner {
    /// Total number of jobs run.
    pub const RUNS: &'static str = "jobs.run";
    /// Prefix of the per-job counters.
    pub const JOB_PREFIX: &'static str = "jobs.";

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
        self.registry.increment(Self::RUNS, 1);
        self.registry
            .increment(&format!("{}{job_name}", Self::JOB_PREFIX), 1);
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
        assert_eq!(registry.value("b"), 0);
    }

    #[test]
    fn clones_share_counters() {
        let registry = MetricsRegistry::new();
        let handle = registry.clone();
        handle.increment("a", 5);
        assert_eq!(registry.value("a"), 5);
    }

    #[test]
    fn increment_wraps_on_overflow() {
        let registry = MetricsRegistry::new();
        registry.increment("a", u64::MAX);
        registry.increment("a", 2);
        assert_eq!(registry.value("a"), 1);
    }

    #[test]
    fn http_layer_records_requests() {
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
    fn job_runner_records_jobs() {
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
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<MetricsRegistry>();
        assert_send_sync::<HttpLayer>();
        assert_send_sync::<JobRunner>();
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
                let http = &http;
                let jobs = &jobs;
                let registry = &registry;
                scope.spawn(move || {
                    for _ in 0..ITERATIONS {
                        http.handle_request("/health");
                        // Distinct per-thread names exercise concurrent
                        // counter creation.
                        jobs.run_job(&format!("job{i}"));
                        registry.increment("direct", 2);
                    }
                });
            }
        });

        assert_eq!(registry.value("http.requests"), THREADS * ITERATIONS);
        assert_eq!(registry.value("http.path./health"), THREADS * ITERATIONS);
        assert_eq!(registry.value("jobs.run"), THREADS * ITERATIONS);
        for i in 0..THREADS {
            assert_eq!(registry.value(&format!("jobs.job{i}")), ITERATIONS);
        }
        assert_eq!(registry.value("direct"), 2 * THREADS * ITERATIONS);
    }

    #[test]
    fn components_outlive_original_registry_binding() {
        // Components hold their own handle, so they can be moved into
        // `'static` threads.
        let registry = MetricsRegistry::new();
        let http = HttpLayer::new(&registry);
        let worker = thread::spawn(move || http.handle_request("/health"));
        worker.join().unwrap();
        assert_eq!(registry.value("http.requests"), 1);
    }
}
