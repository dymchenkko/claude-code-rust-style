//! Behavioral tests for the registry and its recording components.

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
fn increment_by_zero_creates_counter_at_zero() {
    let registry = MetricsRegistry::new();
    registry.increment("a", 0);
    assert_eq!(registry.value("a"), 0);
}

#[test]
fn accepts_owned_and_borrowed_names() {
    let registry = MetricsRegistry::new();
    registry.increment(String::from("a"), 1);
    registry.increment("a", 1);
    assert_eq!(registry.value(String::from("a")), 2);
}

#[test]
fn counters_saturate_instead_of_wrapping() {
    let registry = MetricsRegistry::new();
    registry.increment("a", u64::MAX - 1);
    registry.increment("a", 10);
    assert_eq!(registry.value("a"), u64::MAX);
}

#[test]
fn clones_share_counters() {
    let registry = MetricsRegistry::new();
    let clone = registry.clone();
    clone.increment("a", 3);
    assert_eq!(registry.value("a"), 3);
}

#[test]
fn http_layer_records_total_and_per_path() {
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
fn job_runner_records_total_and_per_job() {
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

    // Neither component's counters leak into the other's namespace.
    assert_eq!(registry.value("http.requests"), 1);
    assert_eq!(registry.value("jobs.run"), 1);
    assert_eq!(registry.value("http.path./health"), 1);
    assert_eq!(registry.value("jobs.cleanup"), 1);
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
                    // Mix shared counters with ones created concurrently by
                    // several threads to exercise the creation path.
                    http.handle_request(format!("/p{}", i % 4));
                    jobs.run_job(format!("j{}", (i + t) % 4));
                    registry.increment("direct", 2);
                }
            });
        }
    });

    let total = THREADS * ITERATIONS;
    assert_eq!(registry.value("http.requests"), total);
    assert_eq!(registry.value("jobs.run"), total);
    assert_eq!(registry.value("direct"), 2 * total);

    let per_path: u64 = (0..4)
        .map(|i| registry.value(format!("http.path./p{i}")))
        .sum();
    let per_job: u64 = (0..4).map(|i| registry.value(format!("jobs.j{i}"))).sum();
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
