//! Application metrics.
//!
//! An application creates one [`MetricsRegistry`] and passes it to its components
//! ([`HttpLayer`], [`JobRunner`]). The registry is a cheap, cloneable handle to shared
//! state: every component built from it records into the same counters, and the
//! application can read them back from its own handle at any time, from any thread.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

/// A thread-safe collection of named `u64` counters.
///
/// Cloning a `MetricsRegistry` produces another handle to the *same* counters.
#[derive(Clone, Default)]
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
    /// Counters wrap on overflow.
    pub fn increment(&self, name: &str, by: u64) {
        // Fast path: the counter already exists, so a shared lock is enough.
        {
            let counters = self.counters.read().unwrap_or_else(PoisonError::into_inner);
            if let Some(counter) = counters.get(name) {
                counter.fetch_add(by, Ordering::Relaxed);
                return;
            }
        }
        // Slow path: create the counter. Another thread may have created it in the
        // meantime, which `entry` handles.
        let mut counters = self.counters.write().unwrap_or_else(PoisonError::into_inner);
        counters
            .entry(name.to_owned())
            .or_default()
            .fetch_add(by, Ordering::Relaxed);
    }

    /// Returns the value of the counter called `name`, or 0 if it was never incremented.
    pub fn value(&self, name: &str) -> u64 {
        let counters = self.counters.read().unwrap_or_else(PoisonError::into_inner);
        counters
            .get(name)
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }
}

impl std::fmt::Debug for MetricsRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let counters = self.counters.read().unwrap_or_else(PoisonError::into_inner);
        let mut map = f.debug_map();
        let mut entries: Vec<_> = counters.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        for (name, counter) in entries {
            map.entry(name, &counter.load(Ordering::Relaxed));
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
    /// Creates a layer that records into `registry` (shared, not copied).
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            registry: registry.clone(),
        }
    }

    /// Records a request: increments `http.requests` and `http.path.<path>`.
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
    /// Creates a runner that records into `registry` (shared, not copied).
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            registry: registry.clone(),
        }
    }

    /// Records a job run: increments `jobs.run` and `jobs.<job_name>`.
    pub fn run_job(&self, job_name: &str) {
        self.registry.increment("jobs.run", 1);
        self.registry.increment(&format!("jobs.{job_name}"), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    fn assert_send_sync<T: Send + Sync + 'static>() {}

    #[test]
    fn types_are_thread_safe() {
        assert_send_sync::<MetricsRegistry>();
        assert_send_sync::<HttpLayer>();
        assert_send_sync::<JobRunner>();
    }

    #[test]
    fn unknown_counter_is_zero() {
        let registry = MetricsRegistry::new();
        assert_eq!(registry.value("nope"), 0);
    }

    #[test]
    fn increment_creates_and_accumulates() {
        let registry = MetricsRegistry::new();
        registry.increment("a", 3);
        registry.increment("a", 4);
        registry.increment("b", 0);
        assert_eq!(registry.value("a"), 7);
        assert_eq!(registry.value("b"), 0);
        assert_eq!(registry.value("c"), 0);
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
        // Components don't touch each other's counters.
        assert_eq!(registry.value("jobs.http.requests"), 0);
    }

    #[test]
    fn concurrent_use_loses_no_increments() {
        const THREADS: u64 = 8;
        const ITERS: u64 = 10_000;

        let registry = MetricsRegistry::new();
        let http = HttpLayer::new(&registry);
        let jobs = JobRunner::new(&registry);

        // Spawned threads need 'static data: move clones of the components in.
        let handles: Vec<_> = (0..THREADS)
            .map(|t| {
                let http = http.clone();
                let jobs = jobs.clone();
                let registry = registry.clone();
                thread::spawn(move || {
                    for i in 0..ITERS {
                        http.handle_request("/health");
                        jobs.run_job("shared");
                        // Each thread also creates its own counters, racing on insertion.
                        jobs.run_job(&format!("t{t}"));
                        registry.increment(&format!("fresh.{}", i % 50), 1);
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }

        assert_eq!(registry.value("http.requests"), THREADS * ITERS);
        assert_eq!(registry.value("http.path./health"), THREADS * ITERS);
        assert_eq!(registry.value("jobs.run"), 2 * THREADS * ITERS);
        assert_eq!(registry.value("jobs.shared"), THREADS * ITERS);
        for t in 0..THREADS {
            assert_eq!(registry.value(&format!("jobs.t{t}")), ITERS);
        }
        let fresh_total: u64 = (0..50).map(|i| registry.value(&format!("fresh.{i}"))).sum();
        assert_eq!(fresh_total, THREADS * ITERS);
    }

    #[test]
    fn concurrent_use_with_scoped_threads_and_borrowed_components() {
        let registry = MetricsRegistry::new();
        let http = HttpLayer::new(&registry);
        thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    for _ in 0..1_000 {
                        http.handle_request("/x");
                    }
                });
            }
            // Reads may happen while writers are running.
            s.spawn(|| {
                let _ = registry.value("http.requests");
            });
        });
        assert_eq!(registry.value("http.path./x"), 4_000);
    }
}
