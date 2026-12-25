use crate::MetricsRegistry;

/// Records job activity into a [`MetricsRegistry`].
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
/// assert_eq!(registry.value("jobs.run"), 1);
/// assert_eq!(registry.value("jobs.cleanup"), 1);
/// ```
#[derive(Clone, Debug)]
pub struct JobRunner {
    registry: MetricsRegistry,
}

impl JobRunner {
    /// Creates a runner that records into `registry`.
    ///
    /// The runner shares the registry's counters; it does not copy them.
    #[must_use]
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            registry: registry.clone(),
        }
    }

    /// Records a run of the job called `job_name`.
    ///
    /// Increments `jobs.run` and `jobs.<job_name>` by one each.
    pub fn run_job(&self, job_name: impl AsRef<str>) {
        self.registry.increment("jobs.run", 1);
        self.registry
            .increment(format!("jobs.{}", job_name.as_ref()), 1);
    }
}
