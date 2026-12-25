//! Application metrics.
//!
//! An application creates one [`MetricsRegistry`] at startup and hands it to its
//! components, such as [`HttpLayer`] and [`JobRunner`]. Each component records its
//! activity as named counters in the shared registry, which the application can read
//! back at any time.
//!
//! All types are cheap to clone, [`Send`], and [`Sync`], so they can be shared freely
//! across threads.
//!
//! # Examples
//!
//! ```
//! use metrics::{HttpLayer, JobRunner, MetricsRegistry};
//!
//! let registry = MetricsRegistry::new();
//! let http = HttpLayer::new(&registry);
//! let jobs = JobRunner::new(&registry);
//!
//! http.handle_request("/health");
//! jobs.run_job("cleanup");
//!
//! assert_eq!(registry.value("http.requests"), 1);
//! assert_eq!(registry.value("http.path./health"), 1);
//! assert_eq!(registry.value("jobs.run"), 1);
//! assert_eq!(registry.value("jobs.cleanup"), 1);
//! ```

mod http;
mod jobs;
mod registry;

pub use http::HttpLayer;
pub use jobs::JobRunner;
pub use registry::MetricsRegistry;

#[cfg(test)]
mod tests {
    use super::*;

    const fn assert_send_sync<T: Send + Sync + 'static>() {}

    #[test]
    fn types_are_send_and_sync() {
        assert_send_sync::<MetricsRegistry>();
        assert_send_sync::<HttpLayer>();
        assert_send_sync::<JobRunner>();
    }

    #[test]
    fn components_share_one_registry_across_threads() {
        const THREADS: u64 = 8;
        const ITERATIONS: u64 = 1_000;

        let registry = MetricsRegistry::new();
        let http = HttpLayer::new(&registry);
        let jobs = JobRunner::new(&registry);

        std::thread::scope(|s| {
            for _ in 0..THREADS {
                s.spawn(|| {
                    for _ in 0..ITERATIONS {
                        http.handle_request("/health");
                        http.handle_request("/users");
                        jobs.run_job("cleanup");
                    }
                });
            }
        });

        let total = THREADS * ITERATIONS;
        assert_eq!(registry.value("http.requests"), 2 * total);
        assert_eq!(registry.value("http.path./health"), total);
        assert_eq!(registry.value("http.path./users"), total);
        assert_eq!(registry.value("jobs.run"), total);
        assert_eq!(registry.value("jobs.cleanup"), total);
    }

    #[test]
    fn components_can_be_moved_into_owned_threads() {
        let registry = MetricsRegistry::new();
        let http = HttpLayer::new(&registry);
        let jobs = JobRunner::new(&registry);

        let handles = [
            std::thread::spawn(move || http.handle_request("/")),
            std::thread::spawn(move || jobs.run_job("index")),
        ];
        for handle in handles {
            handle.join().expect("worker thread panicked");
        }

        assert_eq!(registry.value("http.requests"), 1);
        assert_eq!(registry.value("http.path./"), 1);
        assert_eq!(registry.value("jobs.run"), 1);
        assert_eq!(registry.value("jobs.index"), 1);
    }
}
