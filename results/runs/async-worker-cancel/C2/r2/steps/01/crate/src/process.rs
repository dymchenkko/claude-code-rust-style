//! Bounded, cancellable processing of a batch of [`Job`]s.

use std::collections::VecDeque;
use std::panic;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::work::{DigestState, Job, Report};

/// Processes `jobs` with at most `workers` of them in flight at once.
///
/// Every job ends up in exactly one of [`Report::completed`] (as
/// `(job.id, digest)`) or [`Report::cancelled`]. Neither list has a
/// guaranteed order.
///
/// The digest computation is CPU-bound, so it runs on tokio's blocking thread
/// pool via [`spawn_blocking`](tokio::task::spawn_blocking) rather than on the
/// async worker threads. Other tasks on the same runtime therefore stay
/// responsive while this future is pending, on both the multi-threaded and the
/// current-thread runtime.
///
/// # Cancellation
///
/// Once `cancel` is cancelled, no new jobs are started, and every in-progress
/// job is abandoned before its next round. The returned future then resolves
/// as soon as the workers have observed the cancellation (within roughly one
/// round's worth of time). All jobs that did not finish are reported in
/// [`Report::cancelled`].
///
/// Dropping the returned future before it completes also stops the workers
/// (without cancelling the caller's `cancel` token), so no computation is
/// leaked onto the blocking pool.
///
/// # Panics
///
/// Panics if `workers` is zero. Must be called from within a tokio runtime.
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
/// let expected = digest(&jobs[0]);
///
/// let report = process_all(jobs, 2, CancellationToken::new()).await;
///
/// assert!(report.completed.contains(&(1, expected)));
/// assert!(report.cancelled.is_empty());
/// # }
/// ```
pub async fn process_all(jobs: Vec<Job>, workers: usize, cancel: CancellationToken) -> Report {
    assert!(workers >= 1, "process_all requires at least one worker");

    // A child token lets us stop our own workers when this future is dropped
    // without cancelling the caller's token (which may be shared).
    let cancel = cancel.child_token();
    let _stop_workers_on_drop = cancel.clone().drop_guard();

    let worker_count = workers.min(jobs.len());
    let shared = Arc::new(Shared {
        queue: Mutex::new(jobs.into()),
        report: Mutex::new(Report::default()),
    });

    let mut tasks = JoinSet::new();
    for _ in 0..worker_count {
        let shared = Arc::clone(&shared);
        let cancel = cancel.clone();
        tasks.spawn_blocking(move || run_worker(&shared, &cancel));
    }

    while let Some(result) = tasks.join_next().await {
        if let Err(err) = result
            && err.is_panic()
        {
            // A panicking worker is a bug; surface it to the caller rather
            // than returning a report with a silently missing job.
            panic::resume_unwind(err.into_panic());
        }
        // A non-panic join error means the task was cancelled before it ran
        // (runtime shutdown). It never popped a job, so any jobs it would have
        // handled are still in the queue and get reported below.
    }

    let mut report = std::mem::take(&mut *lock(&shared.report));
    report
        .cancelled
        .extend(lock(&shared.queue).drain(..).map(|job| job.id));
    report
}

/// State shared between the coordinating future and the blocking workers.
struct Shared {
    /// Jobs that no worker has started yet.
    queue: Mutex<VecDeque<Job>>,
    /// Outcomes of jobs that a worker has started.
    report: Mutex<Report>,
}

/// Pulls jobs from the shared queue until it is empty or `cancel` fires.
fn run_worker(shared: &Shared, cancel: &CancellationToken) {
    loop {
        if cancel.is_cancelled() {
            return;
        }
        let Some(job) = lock(&shared.queue).pop_front() else {
            return;
        };
        let outcome = run_job(&job, cancel);
        let mut report = lock(&shared.report);
        match outcome {
            Some(digest) => report.completed.push((job.id, digest)),
            None => report.cancelled.push(job.id),
        }
    }
}

/// Computes `job`'s digest, or returns `None` if `cancel` fires first.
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

/// Locks `mutex`, ignoring poisoning.
///
/// No code panics while holding these locks, and the protected data is
/// consistent after every individual push/pop, so poisoning carries no
/// information here.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::work::digest;

    /// Enough rounds that a job runs for many seconds unless cancelled.
    const ENDLESS: u32 = u32::MAX;

    fn jobs(count: u64, rounds: u32) -> Vec<Job> {
        (0..count)
            .map(|id| Job { id, seed: id * 31 + 5, rounds })
            .collect()
    }

    /// Asserts every job id appears exactly once across both lists.
    fn assert_partition(report: &Report, jobs: &[Job]) {
        let mut seen = HashSet::new();
        for id in report
            .completed
            .iter()
            .map(|(id, _)| *id)
            .chain(report.cancelled.iter().copied())
        {
            assert!(seen.insert(id), "job {id} reported twice");
        }
        let all: HashSet<u64> = jobs.iter().map(|j| j.id).collect();
        assert_eq!(seen, all);
    }

    #[tokio::test]
    async fn completes_all_jobs_with_correct_digests() {
        let jobs = jobs(20, 200);
        let report = process_all(jobs.clone(), 4, CancellationToken::new()).await;

        assert!(report.cancelled.is_empty());
        let mut completed = report.completed.clone();
        completed.sort_unstable();
        let expected: Vec<_> = jobs.iter().map(|j| (j.id, digest(j))).collect();
        assert_eq!(completed, expected);
    }

    #[tokio::test]
    async fn single_worker_and_more_workers_than_jobs() {
        for workers in [1, 100] {
            let jobs = jobs(5, 50);
            let report = process_all(jobs.clone(), workers, CancellationToken::new()).await;
            assert_eq!(report.completed.len(), 5);
            assert_partition(&report, &jobs);
        }
    }

    #[tokio::test]
    async fn empty_input_gives_empty_report() {
        let report = process_all(Vec::new(), 3, CancellationToken::new()).await;
        assert_eq!(report, Report::default());
    }

    #[tokio::test]
    async fn zero_round_jobs_complete() {
        let jobs = vec![Job { id: 9, seed: 1, rounds: 0 }];
        let report = process_all(jobs.clone(), 1, CancellationToken::new()).await;
        assert_eq!(report.completed, vec![(9, digest(&jobs[0]))]);
    }

    #[tokio::test]
    async fn pre_cancelled_token_starts_nothing() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let jobs = jobs(10, ENDLESS);

        let report = process_all(jobs.clone(), 3, cancel).await;

        assert!(report.completed.is_empty());
        assert_partition(&report, &jobs);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancellation_abandons_in_progress_jobs_promptly() {
        let cancel = CancellationToken::new();
        let jobs = jobs(10, ENDLESS);
        let handle = tokio::spawn(process_all(jobs.clone(), 3, cancel.clone()));

        tokio::time::sleep(Duration::from_millis(50)).await;
        let cancelled_at = Instant::now();
        cancel.cancel();
        let report = tokio::time::timeout(Duration::from_secs(2), handle)
            .await
            .expect("process_all did not stop promptly after cancellation")
            .expect("process_all panicked");

        assert!(cancelled_at.elapsed() < Duration::from_secs(1));
        assert!(report.completed.is_empty());
        assert_partition(&report, &jobs);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancellation_mid_batch_keeps_finished_jobs() {
        let cancel = CancellationToken::new();
        // Short jobs first, then ones that never finish on their own.
        let mut jobs = jobs(6, 10);
        jobs.extend((100..104).map(|id| Job { id, seed: id, rounds: ENDLESS }));
        let handle = tokio::spawn(process_all(jobs.clone(), 2, cancel.clone()));

        tokio::time::sleep(Duration::from_millis(100)).await;
        cancel.cancel();
        let report = handle.await.expect("process_all panicked");

        let mut completed = report.completed.clone();
        completed.sort_unstable();
        let expected: Vec<_> = jobs[..6].iter().map(|j| (j.id, digest(j))).collect();
        assert_eq!(completed, expected);
        assert_partition(&report, &jobs);
    }

    /// With a single-threaded runtime, any CPU work done on the async thread
    /// would starve this timer; it must keep firing on schedule.
    #[tokio::test(flavor = "current_thread")]
    async fn other_tasks_stay_responsive() {
        let cancel = CancellationToken::new();
        let jobs = jobs(8, ENDLESS);
        let handle = tokio::spawn(process_all(jobs.clone(), 4, cancel.clone()));

        for _ in 0..10 {
            let start = Instant::now();
            tokio::time::sleep(Duration::from_millis(5)).await;
            assert!(
                start.elapsed() < Duration::from_millis(200),
                "runtime was blocked for {:?}",
                start.elapsed()
            );
        }
        assert!(!handle.is_finished());

        cancel.cancel();
        let report = handle.await.expect("process_all panicked");
        assert_partition(&report, &jobs);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn dropping_the_future_stops_workers_without_cancelling_caller_token() {
        let cancel = CancellationToken::new();
        let handle = tokio::spawn(process_all(jobs(2, ENDLESS), 2, cancel.clone()));
        tokio::time::sleep(Duration::from_millis(20)).await;
        handle.abort();
        let _ = handle.await;

        assert!(!cancel.is_cancelled());
        // If the workers were leaked, they would occupy the blocking pool
        // forever; a fresh batch must still run to completion.
        let report = process_all(jobs(2, 10), 2, cancel).await;
        assert_eq!(report.completed.len(), 2);
    }

    #[tokio::test]
    #[should_panic(expected = "at least one worker")]
    async fn zero_workers_panics() {
        let _ = process_all(jobs(1, 1), 0, CancellationToken::new()).await;
    }
}
