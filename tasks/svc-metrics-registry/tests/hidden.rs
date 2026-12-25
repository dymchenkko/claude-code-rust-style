#[macro_use]
mod support;

use metrics::{HttpLayer, JobRunner, MetricsRegistry};

#[test]
fn registry_counts() {
    let registry = v!(MetricsRegistry::new());
    assert_eq!(registry.value("missing"), 0);
    registry.increment("a", 2);
    registry.increment("a", 3);
    let name = String::from("a");
    assert_eq!(registry.value(&name), 5);
}

#[test]
fn components_record_into_the_shared_registry() {
    let registry = v!(MetricsRegistry::new());
    let http = v!(HttpLayer::new(&registry));
    let jobs = v!(JobRunner::new(&registry));
    http.handle_request("/health");
    http.handle_request("/health");
    http.handle_request("/users");
    jobs.run_job("cleanup");
    assert_eq!(registry.value("http.requests"), 3);
    assert_eq!(registry.value("http.path./health"), 2);
    assert_eq!(registry.value("http.path./users"), 1);
    assert_eq!(registry.value("jobs.run"), 1);
    assert_eq!(registry.value("jobs.cleanup"), 1);
}

#[test]
fn concurrent_use() {
    let registry = v!(MetricsRegistry::new());
    let http = v!(HttpLayer::new(&registry));
    let jobs = v!(JobRunner::new(&registry));
    let (http, jobs) = (&http, &jobs);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(move || {
                for _ in 0..100 {
                    http.handle_request("/x");
                }
            });
            s.spawn(move || {
                for _ in 0..50 {
                    jobs.run_job("sync");
                }
            });
        }
    });
    assert_eq!(registry.value("http.requests"), 400);
    assert_eq!(registry.value("jobs.sync"), 200);
}
