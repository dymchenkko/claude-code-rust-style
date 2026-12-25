//! Thread-safe named counters for application metrics.
//!
//! The crate is built around a single [`MetricsRegistry`] that an application
//! creates once at startup and hands to its components. Components such as
//! [`HttpLayer`] and [`JobRunner`] record their activity into the registry,
//! and the application later reads the counters back by name.
//!
//! [`MetricsRegistry`] is a cheap-to-clone handle: every clone, and every
//! component constructed from it, shares the same underlying counters. All
//! types are `Send + Sync` and can be used from many threads at once.
//!
//! # Counter names
//!
//! | Recorded by                    | Counter names                       |
//! | ------------------------------ | ----------------------------------- |
//! | [`HttpLayer::handle_request`]  | `http.requests`, `http.path.<path>` |
//! | [`JobRunner::run_job`]         | `jobs.run`, `jobs.<job_name>`       |
//!
//! Every distinct path or job name creates a new counter that is kept for the
//! lifetime of the registry. Callers that pass unbounded input (for example
//! raw request paths containing IDs) should normalize it first to keep memory
//! use bounded.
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
