//! Named, thread-safe counters for application metrics.
//!
//! An application creates a single [`MetricsRegistry`] at startup and hands it to
//! the components that record activity, such as [`HttpLayer`] and [`JobRunner`].
//! Components keep a cheap handle to the same underlying registry, so any counter
//! they increment is visible when the application later reads it back through
//! [`MetricsRegistry::value`].
//!
//! All types are `Send + Sync` and can be used from many threads at once.
//! Increments of an existing counter only take a shared read lock plus an atomic
//! add; creating a new counter briefly takes an exclusive lock.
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

#[doc(inline)]
pub use http::HttpLayer;
#[doc(inline)]
pub use jobs::JobRunner;
#[doc(inline)]
pub use registry::MetricsRegistry;
