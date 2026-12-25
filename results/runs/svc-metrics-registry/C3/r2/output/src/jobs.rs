use crate::MetricsRegistry;

/// Counter incremented once for every job run.
const RUNS: &str = "jobs.run";

/// Prefix of the per-job counters; the job name is appended verbatim.
const JOB_PREFIX: &str = "jobs.";

/// Job execution that records run counts into a [`MetricsRegistry`].
///
/// For every job it increments `jobs.run` and `jobs.<job_name>`.
///
/// Note that a job named `run` shares its per-job counter with the `jobs.run` total.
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
#[derive(Debug, Clone)]
pub struct JobRunner {
    registry: MetricsRegistry,
}

impl JobRunner {
    /// Creates a runner recording into `registry`.
    #[must_use]
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            registry: registry.clone(),
        }
    }

    /// Runs the job called `job_name`, incrementing `jobs.run` and `jobs.<job_name>`.
    ///
    /// # Panics
    ///
    /// Panics if the registry's internal lock is poisoned.
    pub fn run_job(&self, job_name: impl AsRef<str>) {
        let job_name = job_name.as_ref();
        self.registry.increment(RUNS, 1);

        let mut name = String::with_capacity(JOB_PREFIX.len() + job_name.len());
        name.push_str(JOB_PREFIX);
        name.push_str(job_name);
        self.registry.increment(name, 1);
    }
}
