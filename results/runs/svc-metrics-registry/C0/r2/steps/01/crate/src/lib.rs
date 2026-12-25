//! Application metrics.
//!
//! An application creates one [`MetricsRegistry`] and hands it to each component at startup.
//! The registry is a cheap, cloneable handle to shared state: every clone (and every component
//! built from it) records into the same counters, so the application can read them back later
//! from its own handle. All types are `Send + Sync` and safe to use from many threads at once.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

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

    /// Adds `by` to the counter called `name`, creating it at 0 first if needed.
    ///
    /// Counters wrap on overflow.
    pub fn increment(&self, name: &str, by: u64) {
        // Fast path: the counter already exists, so a shared lock is enough.
        {
            let counters = self.counters.read().unwrap_or_else(|e| e.into_inner());
            if let Some(counter) = counters.get(name) {
                counter.fetch_add(by, Ordering::Relaxed);
                return;
            }
        }
        // Slow path: create the counter. Another thread may have created it between the two
        // lock acquisitions, which `entry` handles.
        let mut counters = self.counters.write().unwrap_or_else(|e| e.into_inner());
        counters
            .entry(name.to_owned())
            .or_insert_with(|| AtomicU64::new(0))
            .fetch_add(by, Ordering::Relaxed);
    }

    /// Returns the value of the counter called `name`, or 0 if it was never incremented.
    pub fn value(&self, name: &str) -> u64 {
        let counters = self.counters.read().unwrap_or_else(|e| e.into_inner());
        counters
            .get(name)
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }
}

impl std::fmt::Debug for MetricsRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let counters = self.counters.read().unwrap_or_else(|e| e.into_inner());
        let mut map = f.debug_map();
        for (name, counter) in counters.iter() {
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
    /// Creates a layer that records into `registry` (shared with the caller's handle).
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
    /// Creates a runner that records into `registry` (shared with the caller's handle).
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
        // Counters survive the components that recorded them.
        drop(http);
        drop(jobs);
        assert_eq!(registry.value("http.path./health"), 1);
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<MetricsRegistry>();
        assert_send_sync::<HttpLayer>();
        assert_send_sync::<JobRunner>();
    }

    #[test]
    fn concurrent_increments_are_not_lost() {
        const THREADS: u64 = 8;
        const PER_THREAD: u64 = 10_000;
        let registry = MetricsRegistry::new();
        thread::scope(|s| {
            for t in 0..THREADS {
                let registry = &registry;
                s.spawn(move || {
                    for i in 0..PER_THREAD {
                        registry.increment("shared", 1);
                        // Also race on creating many distinct counters.
                        registry.increment(&format!("k{}", i % 100), 1);
                        registry.increment(&format!("t{t}"), 2);
                    }
                });
            }
        });
        assert_eq!(registry.value("shared"), THREADS * PER_THREAD);
        let spread: u64 = (0..100).map(|k| registry.value(&format!("k{k}"))).sum();
        assert_eq!(spread, THREADS * PER_THREAD);
        for t in 0..THREADS {
            assert_eq!(registry.value(&format!("t{t}")), 2 * PER_THREAD);
        }
    }

    #[test]
    fn components_on_spawned_threads() {
        const N: u64 = 1_000;
        let registry = MetricsRegistry::new();
        let http = HttpLayer::new(&registry);
        let jobs = JobRunner::new(&registry);

        // 'static threads (not scoped): components own their handle to the registry.
        let handles: Vec<_> = (0..4)
            .map(|i| {
                let http = http.clone();
                let jobs = jobs.clone();
                thread::spawn(move || {
                    for _ in 0..N {
                        if i % 2 == 0 {
                            http.handle_request("/health");
                        } else {
                            jobs.run_job("cleanup");
                        }
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }

        assert_eq!(registry.value("http.requests"), 2 * N);
        assert_eq!(registry.value("http.path./health"), 2 * N);
        assert_eq!(registry.value("jobs.run"), 2 * N);
        assert_eq!(registry.value("jobs.cleanup"), 2 * N);
    }
}
