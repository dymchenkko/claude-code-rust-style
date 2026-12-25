use std::thread;

use metrics::{HttpLayer, JobRunner, MetricsRegistry};

#[test]
fn unknown_counter_is_zero() {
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
fn clones_share_counters() {
    let registry = MetricsRegistry::new();
    let other = registry.clone();
    other.increment("a", 3);
    assert_eq!(registry.value("a"), 3);
}

#[test]
fn separate_registries_are_independent() {
    let first = MetricsRegistry::new();
    let second = MetricsRegistry::new();
    first.increment("a", 1);
    assert_eq!(second.value("a"), 0);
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
    jobs.run_job("backup");
    jobs.run_job("cleanup");

    assert_eq!(registry.value("jobs.run"), 3);
    assert_eq!(registry.value("jobs.cleanup"), 2);
    assert_eq!(registry.value("jobs.backup"), 1);
}

#[test]
fn components_record_into_the_registry_they_were_given() {
    let registry = MetricsRegistry::new();
    let http = HttpLayer::new(&registry);
    let jobs = JobRunner::new(&registry);

    http.handle_request("/health");
    jobs.run_job("cleanup");

    assert_eq!(registry.value("http.requests"), 1);
    assert_eq!(registry.value("jobs.run"), 1);
    // Neither component touches the other's counters.
    assert_eq!(registry.value("http.path.cleanup"), 0);
    assert_eq!(registry.value("jobs./health"), 0);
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
            let (http, jobs, registry) = (&http, &jobs, &registry);
            s.spawn(move || {
                for i in 0..ITERATIONS {
                    // Mix shared and per-thread names so that counter creation races too.
                    http.handle_request("/shared");
                    http.handle_request(format!("/t{t}"));
                    jobs.run_job(format!("job{}", i % 4));
                    registry.increment(format!("fresh.{t}.{i}"), 1);
                }
            });
        }
    });

    assert_eq!(registry.value("http.requests"), THREADS * ITERATIONS * 2);
    assert_eq!(registry.value("http.path./shared"), THREADS * ITERATIONS);
    for t in 0..THREADS {
        assert_eq!(registry.value(format!("http.path./t{t}")), ITERATIONS);
        assert_eq!(registry.value(format!("fresh.{t}.0")), 1);
    }
    assert_eq!(registry.value("jobs.run"), THREADS * ITERATIONS);
    for j in 0..4 {
        assert_eq!(
            registry.value(format!("jobs.job{j}")),
            THREADS * ITERATIONS / 4
        );
    }
}

#[test]
fn types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<MetricsRegistry>();
    assert_send_sync::<HttpLayer>();
    assert_send_sync::<JobRunner>();
}
