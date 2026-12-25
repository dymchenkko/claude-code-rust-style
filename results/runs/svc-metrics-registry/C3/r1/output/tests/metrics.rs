//! Integration tests for the metrics registry and its recording components.

use std::thread;

use metrics::{HttpLayer, JobRunner, MetricsRegistry};

#[test]
fn unknown_counter_reads_zero() {
    let registry = MetricsRegistry::new();
    assert_eq!(registry.value("missing"), 0);
}

#[test]
fn increments_accumulate_per_name() {
    let registry = MetricsRegistry::new();
    registry.increment("a", 2);
    registry.increment("a", 5);
    registry.increment("b", 1);

    assert_eq!(registry.value("a"), 7);
    assert_eq!(registry.value("b"), 1);
}

#[test]
fn increment_by_zero_creates_counter_without_changing_it() {
    let registry = MetricsRegistry::new();
    registry.increment("a", 0);
    assert_eq!(registry.value("a"), 0);
    registry.increment("a", 3);
    assert_eq!(registry.value("a"), 3);
}

#[test]
fn clones_share_counters() {
    let registry = MetricsRegistry::new();
    let other = registry.clone();
    other.increment("shared", 4);
    assert_eq!(registry.value("shared"), 4);
}

#[test]
fn http_layer_counts_total_and_per_path() {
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
fn job_runner_counts_total_and_per_job() {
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
fn components_given_one_registry_report_into_it() {
    let registry = MetricsRegistry::new();
    let http = HttpLayer::new(&registry);
    let jobs = JobRunner::new(&registry);

    http.handle_request("/health");
    jobs.run_job("cleanup");

    assert_eq!(registry.value("http.requests"), 1);
    assert_eq!(registry.value("jobs.run"), 1);
    // Components do not touch each other's counters.
    assert_eq!(registry.value("jobs.health"), 0);
}

#[test]
fn concurrent_use_loses_no_increments() {
    const THREADS: u64 = 8;
    const ITERATIONS: u64 = 1_000;

    let registry = MetricsRegistry::new();
    let http = HttpLayer::new(&registry);
    let jobs = JobRunner::new(&registry);

    thread::scope(|s| {
        for t in 0..THREADS {
            let (http, jobs) = (&http, &jobs);
            s.spawn(move || {
                for i in 0..ITERATIONS {
                    // Mix shared counters with ones created concurrently by
                    // several threads, to exercise the creation path.
                    http.handle_request(format!("/p{}", i % 16));
                    jobs.run_job(format!("j{}", (i + t) % 16));
                }
            });
        }
    });

    let total = THREADS * ITERATIONS;
    assert_eq!(registry.value("http.requests"), total);
    assert_eq!(registry.value("jobs.run"), total);

    let per_path: u64 = (0..16)
        .map(|i| registry.value(format!("http.path./p{i}")))
        .sum();
    let per_job: u64 = (0..16).map(|i| registry.value(format!("jobs.j{i}"))).sum();
    assert_eq!(per_path, total);
    assert_eq!(per_job, total);
}

#[test]
fn types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<MetricsRegistry>();
    assert_send_sync::<HttpLayer>();
    assert_send_sync::<JobRunner>();
}
