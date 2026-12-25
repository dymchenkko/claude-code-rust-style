//! Integration tests for the metrics crate.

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
    assert_eq!(registry.value("never.touched"), 0);
}

#[test]
fn increment_creates_and_accumulates() {
    let registry = MetricsRegistry::new();
    registry.increment("a", 3);
    registry.increment("a", 4);
    registry.increment(String::from("b"), 1);

    assert_eq!(registry.value("a"), 7);
    assert_eq!(registry.value("b"), 1);
}

#[test]
fn increment_by_zero_creates_counter_at_zero() {
    let registry = MetricsRegistry::new();
    registry.increment("a", 0);
    assert_eq!(registry.value("a"), 0);
}

#[test]
fn increment_saturates() {
    let registry = MetricsRegistry::new();
    registry.increment("a", u64::MAX - 1);
    registry.increment("a", 5);
    assert_eq!(registry.value("a"), u64::MAX);
}

#[test]
fn separate_registries_are_independent() {
    let first = MetricsRegistry::new();
    let second = MetricsRegistry::new();
    first.increment("a", 1);
    assert_eq!(second.value("a"), 0);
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
    registry.increment("custom", 1);

    assert_eq!(registry.value("http.requests"), 1);
    assert_eq!(registry.value("jobs.run"), 1);
    assert_eq!(registry.value("custom"), 1);
}

#[test]
fn concurrent_use_loses_no_increments() {
    const THREADS: u64 = 8;
    const ITERATIONS: u64 = 1_000;

    let registry = MetricsRegistry::new();
    let http = HttpLayer::new(&registry);
    let jobs = JobRunner::new(&registry);

    thread::scope(|scope| {
        for t in 0..THREADS {
            let (http, jobs, registry) = (&http, &jobs, &registry);
            scope.spawn(move || {
                for i in 0..ITERATIONS {
                    http.handle_request("/shared");
                    // Distinct per-thread names exercise concurrent counter creation.
                    http.handle_request(format!("/t{t}"));
                    jobs.run_job(format!("job{}", i % 4));
                    registry.increment("direct", 2);
                }
            });
        }
    });

    let total = THREADS * ITERATIONS;
    assert_eq!(registry.value("http.requests"), 2 * total);
    assert_eq!(registry.value("http.path./shared"), total);
    for t in 0..THREADS {
        assert_eq!(registry.value(format!("http.path./t{t}")), ITERATIONS);
    }
    assert_eq!(registry.value("jobs.run"), total);
    for j in 0..4 {
        assert_eq!(registry.value(format!("jobs.job{j}")), total / 4);
    }
    assert_eq!(registry.value("direct"), 2 * total);
}

#[test]
fn components_can_move_to_other_threads() {
    let registry = MetricsRegistry::new();
    let http = HttpLayer::new(&registry);
    let jobs = JobRunner::new(&registry);

    let handles = [
        thread::spawn(move || http.handle_request("/moved")),
        thread::spawn(move || jobs.run_job("moved")),
    ];
    for handle in handles {
        handle.join().expect("worker thread panicked");
    }

    assert_eq!(registry.value("http.path./moved"), 1);
    assert_eq!(registry.value("jobs.moved"), 1);
}
