//! Concurrent, cancellable processing of a batch of jobs.

use std::panic;

use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::work::{DigestState, Job, Report};

/// What happened to a single job.
enum Outcome {
    Completed { id: u64, digest: u64 },
    Cancelled { id: u64 },
}

/// Processes `jobs` with up to `workers` running at once, stopping early if `cancel` fires.
///
/// Each job is run on tokio's blocking thread pool (via `spawn_blocking`), so the
/// CPU-bound rounds never occupy the runtime's async worker threads, and other tasks on
/// the same runtime stay responsive. This works on both the multi-thread and the
/// current-thread runtime.
///
/// The returned [`Report`] lists `(id, digest)` for every job that finished in
/// `completed`, and the id of every other job in `cancelled`. Neither list has a
/// guaranteed order.
///
/// Once `cancel` is cancelled, no further jobs are started, and jobs in progress are
/// abandoned before their next round. The future then resolves as soon as the in-progress
/// jobs have observed the cancellation, which takes at most about one round.
///
/// If the returned future is dropped before it resolves, in-progress jobs are likewise
/// abandoned at their next round, so no work keeps running in the background.
///
/// # Examples
///
/// ```
/// use jobproc::CancellationToken;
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
/// let report = jobproc::process_all(jobs, 2, CancellationToken::new()).await;
///
/// assert!(report.cancelled.is_empty());
/// assert!(report.completed.contains(&(1, expected)));
/// # }
/// ```
///
/// # Panics
///
/// Panics if `workers` is zero. If processing a job panics, the panic is propagated to
/// the caller.
pub async fn process_all(jobs: Vec<Job>, workers: usize, cancel: CancellationToken) -> Report {
    assert!(
        workers >= 1,
        "process_all requires at least one worker, got {workers}"
    );

    // A child token lets us stop our own jobs when this future is dropped, without
    // cancelling the caller's token. The guard cancels it on drop; at normal completion
    // all jobs are already done, so that is a no-op.
    let token = cancel.child_token();
    let _guard = token.clone().drop_guard();

    let mut report = Report {
        completed: Vec::with_capacity(jobs.len()),
        cancelled: Vec::new(),
    };
    let mut pending = jobs.into_iter();
    let mut running = JoinSet::new();

    loop {
        // Top up to `workers` in-flight jobs, unless cancelled.
        while running.len() < workers && !token.is_cancelled() {
            let Some(job) = pending.next() else { break };
            let token = token.clone();
            running.spawn_blocking(move || run_job(&job, &token));
        }

        let Some(joined) = running.join_next().await else {
            break;
        };
        match joined {
            Ok(Outcome::Completed { id, digest }) => report.completed.push((id, digest)),
            Ok(Outcome::Cancelled { id }) => report.cancelled.push(id),
            Err(e) if e.is_panic() => panic::resume_unwind(e.into_panic()),
            // Tasks are only aborted when the JoinSet is dropped, which cannot happen
            // while we are still polling it.
            Err(e) => unreachable!("job task ended without completing or panicking: {e}"),
        }
    }

    // Anything never started was skipped because of cancellation.
    report.cancelled.extend(pending.map(|job| job.id));
    report
}

/// Runs one job to completion, checking for cancellation before every round.
fn run_job(job: &Job, cancel: &CancellationToken) -> Outcome {
    let mut state = DigestState::new(job.seed);
    for _ in 0..job.rounds {
        if cancel.is_cancelled() {
            return Outcome::Cancelled { id: job.id };
        }
        state.round();
    }
    Outcome::Completed {
        id: job.id,
        digest: state.finish(),
    }
}
