//! Concurrent, cancellable processing of a batch of jobs.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use tokio_util::sync::CancellationToken;

use crate::work::{DigestState, Job, Report};

/// Processes `jobs` using up to `workers` concurrent workers.
///
/// Rounds are CPU-bound, so jobs run on tokio's blocking thread pool rather
/// than on the async worker threads; other tasks on the runtime stay
/// responsive while this future is pending.
///
/// When `cancel` is cancelled, no new jobs are started and in-progress jobs
/// are abandoned before their next round. The returned report lists every
/// finished job in `completed` and every other job in `cancelled`, both in
/// no particular order.
///
/// A `workers` value of 0 is treated as 1. If the returned future is dropped
/// before it resolves, the in-progress jobs are abandoned as if cancelled.
///
/// # Panics
///
/// Must be awaited within a tokio runtime. Panics raised while processing a
/// job are propagated to the caller.
pub async fn process_all(jobs: Vec<Job>, workers: usize, cancel: CancellationToken) -> Report {
    // A child token lets us stop the workers if this future is dropped,
    // without cancelling the caller's token.
    let cancel = cancel.child_token();
    let _stop_on_drop = cancel.clone().drop_guard();

    let worker_count = workers.max(1).min(jobs.len());
    let queue = Arc::new(Mutex::new(VecDeque::from(jobs)));

    let handles: Vec<_> = (0..worker_count)
        .map(|_| {
            let queue = Arc::clone(&queue);
            let cancel = cancel.clone();
            tokio::task::spawn_blocking(move || run_worker(&queue, &cancel))
        })
        .collect();

    let mut report = Report::default();
    let mut panic = None;
    for handle in handles {
        match handle.await {
            Ok(partial) => {
                report.completed.extend(partial.completed);
                report.cancelled.extend(partial.cancelled);
            }
            Err(err) if err.is_panic() => {
                // Stop the other workers, but wait for them so that none
                // outlives this call.
                cancel.cancel();
                panic.get_or_insert(err.into_panic());
            }
            Err(err) => panic!("job worker failed: {err}"),
        }
    }
    if let Some(payload) = panic {
        std::panic::resume_unwind(payload);
    }

    // Jobs that no worker picked up because of cancellation.
    let remaining = lock(&queue).drain(..).map(|job| job.id).collect::<Vec<_>>();
    report.cancelled.extend(remaining);
    report
}

/// Takes jobs from `queue` and runs them until the queue is empty or `cancel`
/// is cancelled. Returns the outcome of the jobs this worker took.
fn run_worker(queue: &Mutex<VecDeque<Job>>, cancel: &CancellationToken) -> Report {
    let mut report = Report::default();
    while !cancel.is_cancelled() {
        let Some(job) = lock(queue).pop_front() else {
            break;
        };
        match run_job(&job, cancel) {
            Some(digest) => report.completed.push((job.id, digest)),
            None => report.cancelled.push(job.id),
        }
    }
    report
}

/// Computes the digest of `job`, checking `cancel` before every round.
/// Returns `None` if the job was abandoned.
fn run_job(job: &Job, cancel: &CancellationToken) -> Option<u64> {
    let mut state = DigestState::new(job.seed);
    for _ in 0..job.rounds {
        if cancel.is_cancelled() {
            return None;
        }
        state.round();
    }
    Some(state.finish())
}

/// Locks `queue`, ignoring poisoning: the queue is only popped or drained,
/// so it is never left in an inconsistent state.
fn lock(queue: &Mutex<VecDeque<Job>>) -> std::sync::MutexGuard<'_, VecDeque<Job>> {
    queue
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::work::digest;

    fn make_jobs(count: u64, rounds: u32) -> Vec<Job> {
        (0..count)
            .map(|id| Job {
                id,
                seed: id * 7 + 1,
                rounds,
            })
            .collect()
    }

    fn sorted(mut ids: Vec<u64>) -> Vec<u64> {
        ids.sort_unstable();
        ids
    }

    /// Checks that every job appears exactly once in `report` and that every
    /// completed digest is correct.
    fn assert_consistent(jobs: &[Job], report: &Report) {
        let mut ids: Vec<u64> = report.completed.iter().map(|&(id, _)| id).collect();
        ids.extend(&report.cancelled);
        assert_eq!(sorted(ids), sorted(jobs.iter().map(|job| job.id).collect()));
        for &(id, value) in &report.completed {
            let job = jobs.iter().find(|job| job.id == id).unwrap();
            assert_eq!(value, digest(job), "wrong digest for job {id}");
        }
    }

    #[tokio::test]
    async fn completes_all_jobs_with_correct_digests() {
        let jobs = make_jobs(20, 50);
        let report = process_all(jobs.clone(), 4, CancellationToken::new()).await;
        assert!(report.cancelled.is_empty());
        assert_eq!(report.completed.len(), jobs.len());
        assert_consistent(&jobs, &report);
    }

    #[tokio::test]
    async fn handles_empty_input_and_zero_rounds() {
        let report = process_all(Vec::new(), 3, CancellationToken::new()).await;
        assert_eq!(report, Report::default());

        let jobs = make_jobs(3, 0);
        let report = process_all(jobs.clone(), 1, CancellationToken::new()).await;
        assert_eq!(report.completed.len(), 3);
        assert_consistent(&jobs, &report);
    }

    #[tokio::test]
    async fn more_workers_than_jobs() {
        let jobs = make_jobs(2, 10);
        let report = process_all(jobs.clone(), 64, CancellationToken::new()).await;
        assert_eq!(report.completed.len(), 2);
        assert_consistent(&jobs, &report);
    }

    #[tokio::test]
    async fn cancelled_before_start_runs_nothing() {
        let jobs = make_jobs(10, 1_000);
        let cancel = CancellationToken::new();
        cancel.cancel();
        let report = process_all(jobs.clone(), 4, cancel).await;
        assert!(report.completed.is_empty());
        assert_eq!(sorted(report.cancelled), (0..10).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn cancellation_stops_promptly() {
        // Far more work than can finish before the cancellation below.
        let jobs = make_jobs(100, 100_000);
        let cancel = CancellationToken::new();
        let task = tokio::spawn(process_all(jobs.clone(), 4, cancel.clone()));

        tokio::time::sleep(Duration::from_millis(50)).await;
        let cancelled_at = Instant::now();
        cancel.cancel();
        let report = tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .expect("process_all did not stop promptly after cancellation")
            .unwrap();

        assert!(cancelled_at.elapsed() < Duration::from_millis(500));
        assert!(!report.cancelled.is_empty());
        assert_consistent(&jobs, &report);
    }

    #[tokio::test]
    async fn some_jobs_complete_before_cancellation() {
        // Short jobs finish quickly; one long job keeps the batch running.
        let mut jobs = make_jobs(8, 10);
        jobs.push(Job {
            id: 100,
            seed: 3,
            rounds: u32::MAX,
        });
        let cancel = CancellationToken::new();
        let task = tokio::spawn(process_all(jobs.clone(), 2, cancel.clone()));

        tokio::time::sleep(Duration::from_millis(200)).await;
        cancel.cancel();
        let report = task.await.unwrap();

        assert_eq!(report.cancelled, vec![100]);
        assert_eq!(report.completed.len(), 8);
        assert_consistent(&jobs, &report);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn runtime_stays_responsive() {
        // On a single-threaded runtime, any job run on the async thread
        // would starve the ticker below.
        let jobs = make_jobs(8, 50_000);
        let cancel = CancellationToken::new();
        let task = tokio::spawn(process_all(jobs, 2, cancel.clone()));

        let mut worst_delay = Duration::ZERO;
        for _ in 0..20 {
            let start = Instant::now();
            tokio::time::sleep(Duration::from_millis(5)).await;
            worst_delay = worst_delay.max(start.elapsed());
        }
        cancel.cancel();
        task.await.unwrap();

        assert!(
            worst_delay < Duration::from_millis(100),
            "ticker was delayed by {worst_delay:?}"
        );
    }

    #[tokio::test]
    async fn dropping_the_future_stops_workers() {
        let jobs = vec![Job {
            id: 1,
            seed: 1,
            rounds: u32::MAX,
        }];
        let cancel = CancellationToken::new();
        let task = tokio::spawn(process_all(jobs, 1, cancel.clone()));
        tokio::time::sleep(Duration::from_millis(20)).await;
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        // The caller's token is untouched.
        assert!(!cancel.is_cancelled());
    }
}
