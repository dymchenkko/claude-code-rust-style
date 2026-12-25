use crate::MetricsRegistry;

/// Records background job metrics into a [`MetricsRegistry`].
///
/// Each run job increments `jobs.run` and `jobs.<job_name>`.
///
/// # Examples
///
/// ```
/// use metrics::{JobRunner, MetricsRegistry};
///
/// let registry = MetricsRegistry::new();
/// let jobs = JobRunner::new(&registry);
/// jobs.run_job("cleanup");
///
/// assert_eq!(registry.value("jobs.cleanup"), 1);
/// ```
#[derive(Debug, Clone)]
pub struct JobRunner {
    registry: MetricsRegistry,
}

impl JobRunner {
    /// Creates a runner that records into `registry`.
    #[must_use]
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            registry: registry.clone(),
        }
    }

    /// Records one run of the job called `job_name`.
    ///
    /// # Panics
    ///
    /// Panics if the registry's internal lock was poisoned.
    pub fn run_job(&self, job_name: impl AsRef<str>) {
        self.registry.increment("jobs.run", 1);
        self.registry
            .increment(format!("jobs.{}", job_name.as_ref()), 1);
    }
}
