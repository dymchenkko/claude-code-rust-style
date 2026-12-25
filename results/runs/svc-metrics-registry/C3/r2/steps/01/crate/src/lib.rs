//! Thread-safe named counters and the components that record into them.
//!
//! A [`MetricsRegistry`] holds a set of monotonically increasing `u64` counters, each identified by
//! a string name. Counters are created on first increment; reading a counter that was never
//! incremented yields `0`.
//!
//! Components such as [`HttpLayer`] and [`JobRunner`] are constructed from a registry and record
//! their activity into it. The registry is a cheap, shared handle: cloning it (which is what the
//! components do internally) yields another handle onto the *same* counters, so an application
//! creates one registry at startup, hands it to every component, and later reads the counters back
//! from its own handle.
//!
//! All types are `Send + Sync` and can be used concurrently from many threads.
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
