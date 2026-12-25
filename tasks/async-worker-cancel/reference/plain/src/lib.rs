//! Concurrent job processing for the digest service.

pub mod work;

use tokio::task::JoinSet;
pub use tokio_util::sync::CancellationToken;
use work::{DigestState, Job, Report};

/// Rounds between cooperative yields (~100 µs of work).
const ROUNDS_PER_YIELD: u32 = 32;

/// Runs one job, yielding regularly. Returns `None` if cancelled first.
async fn run_job(job: Job, cancel: CancellationToken) -> (u64, Option<u64>) {
    let mut state = DigestState::new(job.seed);
    for round in 0..job.rounds {
        if round % ROUNDS_PER_YIELD == 0 {
            if cancel.is_cancelled() {
                return (job.id, None);
            }
            tokio::task::yield_now().await;
        }
        state.round();
    }
    (job.id, Some(state.finish()))
}

/// Processes `jobs` with at most `workers` running concurrently.
pub async fn process_all(jobs: Vec<Job>, workers: usize, cancel: CancellationToken) -> Report {
    let mut report = Report::default();
    let mut pending = jobs.into_iter();
    let mut running = JoinSet::new();
    loop {
        while running.len() < workers.max(1) && !cancel.is_cancelled() {
            let Some(job) = pending.next() else { break };
            running.spawn(run_job(job, cancel.clone()));
        }
        let Some(joined) = running.join_next().await else { break };
        match joined.expect("job task panicked") {
            (id, Some(digest)) => report.completed.push((id, digest)),
            (id, None) => report.cancelled.push(id),
        }
    }
    report.cancelled.extend(pending.map(|job| job.id));
    report
}
