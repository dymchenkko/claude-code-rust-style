//! Bounded, cancellable batch processing of [`Job`]s.

use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::work::{DigestState, Job, Report};

/// What happened to a single job that was started.
enum Outcome {
    Completed { id: u64, digest: u64 },
    Cancelled { id: u64 },
}

/// Processes `jobs` with at most `workers` running at once, stopping early if `cancel` fires.
///
/// Digest computation is CPU-bound, so each job runs on tokio's blocking thread pool
/// (via [`spawn_blocking`](tokio::task::spawn_blocking)) rather than on the async worker
/// threads. Other tasks on the same runtime therefore stay responsive while this runs,
/// regardless of how many runtime worker threads there are.
///
/// Every job ends up in exactly one of the report's lists:
///
/// - [`Report::completed`] gets `(job.id, digest)` for each job that ran all its rounds.
///   Order is unspecified.
/// - [`Report::cancelled`] gets the id of each job that didn't finish: jobs that were
///   never started and jobs abandoned mid-way.
///
/// # Cancellation
///
/// Once `cancel` is cancelled, no new jobs are started, and running jobs stop before
/// their next round. The returned future resolves as soon as the in-flight jobs have
/// observed the cancellation, which takes at most about one round.
///
/// Dropping the returned future before it completes also stops any in-flight jobs at
/// their next round, so no CPU work is left running in the background. This does not
/// cancel the caller's `cancel` token.
///
/// # Panics
///
/// Panics if `workers` is zero. If computing a digest panics, the panic is propagated
/// to the caller.
///
/// Must be awaited from within a tokio runtime.
///
/// # Examples
///
/// ```
/// use jobproc::{CancellationToken, Job, process_all, work::digest};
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
/// assert!(report.cancelled.is_empty());
/// assert!(report.completed.contains(&(1, expected)));
/// # }
/// ```
pub async fn process_all(jobs: Vec<Job>, workers: usize, cancel: CancellationToken) -> Report {
    assert!(workers >= 1, "process_all requires at least one worker");

    // A child token lets us stop in-flight jobs when this future is dropped, without
    // cancelling the caller's token. Cancelling `cancel` still propagates to `token`.
    let token = cancel.child_token();
    let _stop_on_drop = token.clone().drop_guard();

    let mut report = Report::default();
    let mut pending = jobs.into_iter();
    let mut running = JoinSet::new();

    loop {
        while running.len() < workers && !token.is_cancelled() {
            let Some(job) = pending.next() else { break };
            let token = token.clone();
            running.spawn_blocking(move || run_job(&job, &token));
        }

        match running.join_next().await {
            Some(Ok(Outcome::Completed { id, digest })) => report.completed.push((id, digest)),
            Some(Ok(Outcome::Cancelled { id })) => report.cancelled.push(id),
            Some(Err(err)) => match err.try_into_panic() {
                Ok(payload) => std::panic::resume_unwind(payload),
                // Blocking tasks are never aborted by us, and the set is never shut down
                // while we hold it, so the only other failure mode is unreachable.
                Err(err) => unreachable!("job task failed without panicking: {err}"),
            },
            // Nothing running: either every job is done, or we are cancelled and won't
            // start more.
            None => break,
        }
    }

    report.cancelled.extend(pending.map(|job| job.id));
    report
}

/// Runs one job to completion on the current thread, checking `cancel` before each round.
fn run_job(job: &Job, cancel: &CancellationToken) -> Outcome {
    let mut state = DigestState::new(job.seed);
    for _ in 0..job.rounds {
        if cancel.is_cancelled() {
            return Outcome::Cancelled { id: job.id };
        }
        state.round();
    }
    Outcome::Completed { id: job.id, digest: state.finish() }
}
