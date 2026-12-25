//! Application metrics.
//!
//! A [`MetricsRegistry`] stores named, monotonically increasing counters. Components such as
//! [`HttpLayer`] and [`JobRunner`] record their activity into a registry that the application
//! creates once at startup and later reads back.
//!
//! All types are [`Send`] and [`Sync`] and are meant to be shared across many threads.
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

mod components;
mod registry;

pub use components::{HttpLayer, JobRunner};
pub use registry::MetricsRegistry;
