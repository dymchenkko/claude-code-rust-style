//! Concurrent job processing for the digest service.
//!
//! The entry point is [`process_all`], which runs a batch of [`work::Job`]s with
//! bounded concurrency and supports prompt cancellation via a [`CancellationToken`].
//!
//! Digest rounds are pure CPU work, so jobs run on tokio's blocking thread pool
//! rather than on the async worker threads. This keeps other tasks on the same
//! runtime responsive regardless of how many jobs are in flight, and works on both
//! the current-thread and multi-thread runtimes.

pub mod work;

pub use tokio_util::sync::CancellationToken;

use tokio::task::JoinSet;
use work::{DigestState, Job, Report};

/// Processes `jobs` with at most `workers` running at once, honouring `cancel`.
///
/// Every finished job is recorded in [`Report::completed`] as `(job.id, digest)`.
/// Results are in completion order, not input order.
///
/// When `cancel` is cancelled, no further jobs are started, and jobs in progress
/// stop before their next round. Every job that did not finish, started or not,
/// is listed in [`Report::cancelled`]. Dropping the returned future also stops
/// in-progress jobs at their next round.
///
/// Jobs run on tokio's blocking thread pool, so this must be awaited from within
/// a tokio runtime.
///
/// # Examples
///
/// ```
/// use jobproc::{process_all, CancellationToken};
/// use jobproc::work::{digest, Job};
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() {
/// let jobs = vec![Job { id: 1, seed: 7, rounds: 10 }, Job { id: 2, seed: 8, rounds: 10 }];
/// let report = process_all(jobs.clone(), 2, CancellationToken::new()).await;
///
/// assert!(report.cancelled.is_empty());
/// assert_eq!(report.completed.len(), 2);
/// for job in &jobs {
///     assert!(report.completed.contains(&(job.id, digest(job))));
/// }
/// # }
/// ```
///
/// # Panics
///
/// Panics if `workers` is zero, if called outside a tokio runtime, or if a job
/// panics (the job's panic is propagated).
pub async fn process_all(jobs: Vec<Job>, workers: usize, cancel: CancellationToken) -> Report {
    assert!(workers >= 1, "process_all requires at least one worker, got {workers}");

    // A child token lets us stop our own blocking jobs when this future is
    // dropped, without cancelling the caller's token.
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

        let Some(joined) = running.join_next().await else { break };
        match joined {
            Ok(Outcome::Completed(id, digest)) => report.completed.push((id, digest)),
            Ok(Outcome::Cancelled(id)) => report.cancelled.push(id),
            Err(e) if e.is_panic() => std::panic::resume_unwind(e.into_panic()),
            // Blocking tasks are never aborted, and the runtime only cancels
            // tasks while shutting down, at which point nobody awaits us.
            Err(e) => unreachable!("job task failed without panicking: {e}"),
        }
    }

    report.cancelled.extend(pending.map(|job| job.id));
    report
}

/// How a single job ended.
enum Outcome {
    Completed(u64, u64),
    Cancelled(u64),
}

/// Runs one job to completion, checking `token` before every round.
fn run_job(job: &Job, token: &CancellationToken) -> Outcome {
    let mut state = DigestState::new(job.seed);
    for _ in 0..job.rounds {
        if token.is_cancelled() {
            return Outcome::Cancelled(job.id);
        }
        state.round();
    }
    Outcome::Completed(job.id, state.finish())
}
