use crate::MetricsRegistry;

/// Records background job metrics into a [`MetricsRegistry`].
///
/// Each job run increments `jobs.run` and `jobs.<job_name>`.
///
/// Cloning is cheap; clones record into the same registry.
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
#[derive(Clone, Debug)]
pub struct JobRunner {
    registry: MetricsRegistry,
}

impl JobRunner {
    /// Creates a job runner that records into `registry`.
    #[must_use]
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            registry: registry.clone(),
        }
    }

    /// Records a run of the job called `job_name`.
    ///
    /// Increments `jobs.run` and `jobs.<job_name>` by one.
    pub fn run_job(&self, job_name: impl AsRef<str>) {
        self.registry.increment("jobs.run", 1);
        self.registry
            .increment(format!("jobs.{}", job_name.as_ref()), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_total_and_per_job() {
        let registry = MetricsRegistry::new();
        let jobs = JobRunner::new(&registry);

        jobs.run_job("cleanup");
        jobs.run_job("cleanup");
        jobs.run_job(String::from("report"));

        assert_eq!(registry.value("jobs.run"), 3);
        assert_eq!(registry.value("jobs.cleanup"), 2);
        assert_eq!(registry.value("jobs.report"), 1);
        assert_eq!(registry.value("jobs.other"), 0);
    }
}
