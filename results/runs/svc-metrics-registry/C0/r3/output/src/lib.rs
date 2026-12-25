//! Application metrics.
//!
//! A [`MetricsRegistry`] is a cheaply cloneable handle to a shared set of named
//! counters. Components such as [`HttpLayer`] and [`JobRunner`] keep their own
//! handle to the same underlying registry, so the application can create one
//! registry at startup, hand it to every component, and read the counters later.
//! All types are `Send + Sync` and can be used from many threads at once.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

/// A thread-safe registry of named `u64` counters.
///
/// Cloning a `MetricsRegistry` produces another handle to the *same* counters.
#[derive(Clone, Default)]
pub struct MetricsRegistry {
    counters: Arc<RwLock<HashMap<String, Arc<AtomicU64>>>>,
}

impl MetricsRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `by` to the counter called `name`, creating it at 0 if needed.
    ///
    /// Counters wrap on overflow.
    pub fn increment(&self, name: &str, by: u64) {
        self.counter(name).fetch_add(by, Ordering::Relaxed);
    }

    /// Returns the value of the counter called `name`, or 0 if it does not exist.
    pub fn value(&self, name: &str) -> u64 {
        // Counters only ever hold plain integers, so a poisoned lock leaves no
        // broken invariant behind; recover the guard rather than panicking.
        let counters = self.counters.read().unwrap_or_else(PoisonError::into_inner);
        counters.get(name).map_or(0, |c| c.load(Ordering::Relaxed))
    }

    /// Returns the counter called `name`, creating it if needed.
    fn counter(&self, name: &str) -> Arc<AtomicU64> {
        // Fast path: the counter already exists, so a shared lock suffices.
        {
            let counters = self.counters.read().unwrap_or_else(PoisonError::into_inner);
            if let Some(c) = counters.get(name) {
                return Arc::clone(c);
            }
        }
        let mut counters = self
            .counters
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        Arc::clone(counters.entry(name.to_owned()).or_default())
    }
}

impl std::fmt::Debug for MetricsRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let counters = self.counters.read().unwrap_or_else(PoisonError::into_inner);
        let mut map = f.debug_map();
        let mut names: Vec<_> = counters.keys().collect();
        names.sort();
        for name in names {
            map.entry(name, &counters[name].load(Ordering::Relaxed));
        }
        map.finish()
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

    /// Records a request for `path`: increments `http.requests` and `http.path.<path>`.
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

    /// Records a run of `job_name`: increments `jobs.run` and `jobs.<job_name>`.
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
    fn unknown_counter_is_zero() {
        let registry = MetricsRegistry::new();
        assert_eq!(registry.value("nope"), 0);
    }

    #[test]
    fn increment_creates_and_accumulates() {
        let registry = MetricsRegistry::new();
        registry.increment("a", 0);
        assert_eq!(registry.value("a"), 0);
        registry.increment("a", 3);
        registry.increment("a", 4);
        registry.increment("b", 1);
        assert_eq!(registry.value("a"), 7);
        assert_eq!(registry.value("b"), 1);
    }

    #[test]
    fn clones_share_counters() {
        let registry = MetricsRegistry::new();
        let other = registry.clone();
        other.increment("x", 2);
        assert_eq!(registry.value("x"), 2);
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
        jobs.run_job("email");
        jobs.run_job("cleanup");
        assert_eq!(registry.value("jobs.run"), 3);
        assert_eq!(registry.value("jobs.cleanup"), 2);
        assert_eq!(registry.value("jobs.email"), 1);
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
        // Components must not leak into each other's namespaces.
        assert_eq!(registry.value("jobs.http.requests"), 0);
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<MetricsRegistry>();
        assert_send_sync::<HttpLayer>();
        assert_send_sync::<JobRunner>();
    }

    #[test]
    fn concurrent_use_loses_no_updates() {
        const THREADS: u64 = 8;
        const ITERS: u64 = 10_000;

        let registry = MetricsRegistry::new();
        let http = HttpLayer::new(&registry);
        let jobs = JobRunner::new(&registry);

        let handles: Vec<_> = (0..THREADS)
            .map(|i| {
                let http = http.clone();
                let jobs = jobs.clone();
                let registry = registry.clone();
                thread::spawn(move || {
                    for n in 0..ITERS {
                        http.handle_request("/health");
                        jobs.run_job("shared");
                        // Also race on counter creation with distinct names.
                        jobs.run_job(&format!("t{i}"));
                        registry.increment("direct", 2);
                        let _ = registry.value(&format!("http.path./p{n}"));
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }

        let total = THREADS * ITERS;
        assert_eq!(registry.value("http.requests"), total);
        assert_eq!(registry.value("http.path./health"), total);
        assert_eq!(registry.value("jobs.shared"), total);
        assert_eq!(registry.value("jobs.run"), 2 * total);
        assert_eq!(registry.value("direct"), 2 * total);
        for i in 0..THREADS {
            assert_eq!(registry.value(&format!("jobs.t{i}")), ITERS);
        }
    }
}
