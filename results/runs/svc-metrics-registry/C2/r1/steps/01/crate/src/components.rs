use crate::MetricsRegistry;

/// Counter incremented once for every request handled by an [`HttpLayer`].
const HTTP_REQUESTS: &str = "http.requests";
/// Prefix of the per-path counters recorded by an [`HttpLayer`].
const HTTP_PATH_PREFIX: &str = "http.path.";
/// Counter incremented once for every job run by a [`JobRunner`].
const JOBS_RUN: &str = "jobs.run";
/// Prefix of the per-job counters recorded by a [`JobRunner`].
const JOBS_PREFIX: &str = "jobs.";

/// An HTTP layer that records request metrics into a [`MetricsRegistry`].
///
/// Each handled request increments `http.requests` and `http.path.<path>`.
///
/// # Examples
///
/// ```
/// use metrics::{HttpLayer, MetricsRegistry};
///
/// let registry = MetricsRegistry::new();
/// let http = HttpLayer::new(&registry);
///
/// http.handle_request("/health");
/// http.handle_request("/users");
///
/// assert_eq!(registry.value("http.requests"), 2);
/// assert_eq!(registry.value("http.path./health"), 1);
/// ```
#[derive(Debug, Clone)]
pub struct HttpLayer {
    registry: MetricsRegistry,
}

impl HttpLayer {
    /// Creates an HTTP layer that records into `registry`.
    ///
    /// The layer shares the registry's counters; the caller can keep reading them from
    /// `registry`.
    #[must_use]
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            registry: registry.clone(),
        }
    }

    /// Handles a request for `path`, incrementing `http.requests` and `http.path.<path>`.
    pub fn handle_request(&self, path: impl AsRef<str>) {
        self.registry.increment(HTTP_REQUESTS, 1);
        self.registry
            .increment(format!("{HTTP_PATH_PREFIX}{}", path.as_ref()), 1);
    }
}

/// A job runner that records job metrics into a [`MetricsRegistry`].
///
/// Each job run increments `jobs.run` and `jobs.<job_name>`.
///
/// # Examples
///
/// ```
/// use metrics::{JobRunner, MetricsRegistry};
///
/// let registry = MetricsRegistry::new();
/// let jobs = JobRunner::new(&registry);
///
/// jobs.run_job("cleanup");
///
/// assert_eq!(registry.value("jobs.run"), 1);
/// assert_eq!(registry.value("jobs.cleanup"), 1);
/// ```
#[derive(Debug, Clone)]
pub struct JobRunner {
    registry: MetricsRegistry,
}

impl JobRunner {
    /// Creates a job runner that records into `registry`.
    ///
    /// The runner shares the registry's counters; the caller can keep reading them from
    /// `registry`.
    #[must_use]
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            registry: registry.clone(),
        }
    }

    /// Runs the job called `job_name`, incrementing `jobs.run` and `jobs.<job_name>`.
    pub fn run_job(&self, job_name: impl AsRef<str>) {
        self.registry.increment(JOBS_RUN, 1);
        self.registry
            .increment(format!("{JOBS_PREFIX}{}", job_name.as_ref()), 1);
    }
}
