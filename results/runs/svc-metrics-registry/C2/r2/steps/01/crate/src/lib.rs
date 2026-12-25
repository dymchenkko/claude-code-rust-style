//! Application metrics.
//!
//! A [`MetricsRegistry`] holds named, monotonically increasing counters. Components such as
//! [`HttpLayer`] and [`JobRunner`] record their activity into a shared registry, which the
//! application can read at any time.
//!
//! All types are [`Send`] and [`Sync`] and can be used from many threads at once. A registry is
//! a cheap handle to shared state: cloning it, or passing it to a component, shares the same
//! counters.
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
