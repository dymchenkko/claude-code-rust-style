//! Integration tests for the metrics crate.

use std::sync::Arc;
use std::thread;

use metrics::{HttpLayer, JobRunner, MetricsRegistry};

#[test]
fn types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<MetricsRegistry>();
    assert_send_sync::<HttpLayer>();
    assert_send_sync::<JobRunner>();
}

#[test]
fn unknown_counter_is_zero() {
    let registry = MetricsRegistry::new();
    assert_eq!(registry.value("missing"), 0);
}

#[test]
fn increment_accumulates() {
    let registry = MetricsRegistry::new();
    registry.increment("a", 1);
    registry.increment("a", 41);
    registry.increment(String::from("b"), 7);
    assert_eq!(registry.value("a"), 42);
    assert_eq!(registry.value(String::from("b")), 7);
}

#[test]
fn clones_share_counters() {
    let registry = MetricsRegistry::new();
    let clone = registry.clone();
    clone.increment("a", 3);
    assert_eq!(registry.value("a"), 3);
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
    jobs.run_job("backup");
    jobs.run_job("cleanup");

    assert_eq!(registry.value("jobs.run"), 3);
    assert_eq!(registry.value("jobs.cleanup"), 2);
    assert_eq!(registry.value("jobs.backup"), 1);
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
fn separate_registries_are_independent() {
    let first = MetricsRegistry::new();
    let second = MetricsRegistry::new();
    HttpLayer::new(&first).handle_request("/a");
    assert_eq!(second.value("http.requests"), 0);
}

#[test]
fn concurrent_use_loses_no_increments() {
    const THREADS: u64 = 8;
    const ITERATIONS: u64 = 1_000;

    let registry = MetricsRegistry::new();
    let http = Arc::new(HttpLayer::new(&registry));
    let jobs = JobRunner::new(&registry);

    let handles: Vec<_> = (0..THREADS)
        .map(|t| {
            let http = Arc::clone(&http);
            let jobs = jobs.clone();
            let registry = registry.clone();
            thread::spawn(move || {
                for i in 0..ITERATIONS {
                    http.handle_request("/shared");
                    http.handle_request(format!("/thread/{t}"));
                    jobs.run_job("shared");
                    jobs.run_job(format!("job{}", i % 10));
                    registry.increment("direct", 2);
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().expect("worker thread panicked");
    }

    assert_eq!(registry.value("http.requests"), 2 * THREADS * ITERATIONS);
    assert_eq!(registry.value("http.path./shared"), THREADS * ITERATIONS);
    for t in 0..THREADS {
        assert_eq!(registry.value(format!("http.path./thread/{t}")), ITERATIONS);
    }
    assert_eq!(registry.value("jobs.run"), 2 * THREADS * ITERATIONS);
    assert_eq!(registry.value("jobs.shared"), THREADS * ITERATIONS);
    for j in 0..10 {
        assert_eq!(
            registry.value(format!("jobs.job{j}")),
            THREADS * ITERATIONS / 10
        );
    }
    assert_eq!(registry.value("direct"), 2 * THREADS * ITERATIONS);
}
