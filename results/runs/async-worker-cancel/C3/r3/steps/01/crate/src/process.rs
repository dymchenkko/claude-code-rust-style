//! Bounded, cancellable batch processing of jobs.

use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::work::{DigestState, Job, Report};

/// Processes `jobs`, running at most `workers` of them at the same time.
///
/// Every finished job is recorded in [`Report::completed`] as `(job.id, digest)`;
/// the order of entries is unspecified.
///
/// When `cancel` is cancelled, no further jobs are started, and jobs in progress
/// are abandoned before their next round. The returned future resolves once all
/// in-progress jobs have stopped. Every job that did not finish, whether it was
/// abandoned or never started, is listed in [`Report::cancelled`]. A job whose
/// last round completed before cancellation was observed counts as completed.
///
/// Jobs run on tokio's blocking thread pool, so the async worker threads stay
/// free for other tasks. Dropping the returned future before it resolves stops
/// the in-progress jobs as if `cancel` had been cancelled (without cancelling
/// `cancel` itself).
///
/// This function must be called from within a tokio runtime.
///
/// # Examples
///
/// ```
/// use jobproc::{process_all, CancellationToken};
/// use jobproc::work::{digest, Job};
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() {
/// let jobs = vec![
///     Job { id: 1, seed: 7, rounds: 10 },
///     Job { id: 2, seed: 8, rounds: 20 },
/// ];
/// let expected = digest(&jobs[0]);
///
/// let report = process_all(jobs, 2, CancellationToken::new()).await;
///
/// assert!(report.completed.contains(&(1, expected)));
/// assert_eq!(report.completed.len(), 2);
/// assert!(report.cancelled.is_empty());
/// # }
/// ```
///
/// # Panics
///
/// Panics if `workers` is zero, or if processing a job panics.
pub async fn process_all(jobs: Vec<Job>, workers: usize, cancel: CancellationToken) -> Report {
    assert!(
        workers >= 1,
        "process_all requires at least one worker, got {workers}"
    );

    // A child token lets us stop in-flight jobs when this future is dropped,
    // without cancelling the caller's token.
    let cancel = cancel.child_token();
    let _stop_on_drop = cancel.clone().drop_guard();

    let mut report = Report::default();
    let mut pending = jobs.into_iter();
    let mut running = JoinSet::new();

    loop {
        while running.len() < workers && !cancel.is_cancelled() {
            let Some(job) = pending.next() else { break };
            let token = cancel.clone();
            running.spawn_blocking(move || run(&job, &token));
        }

        let Some(joined) = running.join_next().await else {
            break;
        };
        match joined {
            Ok(Outcome::Completed(id, digest)) => report.completed.push((id, digest)),
            Ok(Outcome::Cancelled(id)) => report.cancelled.push(id),
            Err(err) if err.is_panic() => std::panic::resume_unwind(err.into_panic()),
            Err(err) => {
                panic!("job task was cancelled unexpectedly (runtime shutting down?): {err}")
            }
        }
    }

    report.cancelled.extend(pending.map(|job| job.id));
    report
}

/// Result of running a single job.
enum Outcome {
    Completed(u64, u64),
    Cancelled(u64),
}

/// Runs `job` to completion, checking `cancel` before every round.
fn run(job: &Job, cancel: &CancellationToken) -> Outcome {
    let mut state = DigestState::new(job.seed);
    for _ in 0..job.rounds {
        if cancel.is_cancelled() {
            return Outcome::Cancelled(job.id);
        }
        state.round();
    }
    Outcome::Completed(job.id, state.finish())
}
