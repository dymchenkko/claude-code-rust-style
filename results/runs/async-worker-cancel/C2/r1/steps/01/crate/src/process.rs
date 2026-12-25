//! Bounded, cancellable, concurrent processing of [`Job`]s.

use std::panic;

use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::work::{DigestState, Job, Report};

/// Processes `jobs` with at most `workers` of them running at the same time.
///
/// Each job runs `DigestState::new(job.seed)`, then `round()` `job.rounds` times, then
/// `finish()`. The `(job.id, digest)` pair of every finished job is put in
/// [`Report::completed`]; completion order is unspecified.
///
/// The digest computation is CPU-bound, so jobs run on Tokio's blocking thread pool rather
/// than on the async worker threads. Other tasks on the same runtime stay responsive while
/// this function runs, including on a current-thread runtime.
///
/// # Cancellation
///
/// When `cancel` is cancelled, no new jobs are started and every in-progress job is abandoned
/// before its next round. The returned future then resolves promptly, and the id of every job
/// that did not finish is put in [`Report::cancelled`]. Every job appears in exactly one of
/// the two lists.
///
/// Dropping the returned future before it resolves also abandons in-progress jobs at their
/// next round, so no CPU work outlives the future. The caller's `cancel` token is not
/// affected by this.
///
/// # Panics
///
/// Panics if `workers` is 0, or if called outside a Tokio runtime.
///
/// # Examples
///
/// ```
/// use jobproc::{CancellationToken, process_all, work::Job};
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() {
/// let jobs = vec![
///     Job { id: 1, seed: 7, rounds: 100 },
///     Job { id: 2, seed: 8, rounds: 100 },
/// ];
/// let report = process_all(jobs, 2, CancellationToken::new()).await;
/// assert_eq!(report.completed.len(), 2);
/// assert!(report.cancelled.is_empty());
/// # }
/// ```
pub async fn process_all(jobs: Vec<Job>, workers: usize, cancel: CancellationToken) -> Report {
    run_pool(jobs, workers, cancel, run_job).await
}

/// Runs one job, checking `cancel` before every round.
///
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

/// The scheduling logic behind [`process_all`], generic over the per-job function so tests
/// can observe concurrency.
async fn run_pool<F>(jobs: Vec<Job>, workers: usize, cancel: CancellationToken, run: F) -> Report
where
    F: Fn(&Job, &CancellationToken) -> Option<u64> + Clone + Send + 'static,
{
    assert!(workers >= 1, "`workers` must be at least 1");

    // A child token lets us cancel in-flight jobs if this future is dropped, without
    // cancelling the caller's token.
    let cancel = cancel.child_token();
    let _cancel_on_drop = cancel.clone().drop_guard();

    let mut report = Report::default();
    let mut pending = jobs.into_iter();
    let mut in_flight = JoinSet::new();

    loop {
        while in_flight.len() < workers && !cancel.is_cancelled() {
            let Some(job) = pending.next() else { break };
            let cancel = cancel.clone();
            let run = run.clone();
            in_flight.spawn_blocking(move || {
                let digest = run(&job, &cancel);
                (job.id, digest)
            });
        }

        // In-flight jobs notice cancellation within one round, so awaiting them here (rather
        // than also selecting on `cancel`) still resolves promptly.
        let Some(joined) = in_flight.join_next().await else {
            break; // Nothing in flight, and nothing more will be started.
        };
        match joined {
            Ok((id, Some(digest))) => report.completed.push((id, digest)),
            Ok((id, None)) => report.cancelled.push(id),
            Err(e) if e.is_panic() => panic::resume_unwind(e.into_panic()),
            // We never abort tasks, and this future cannot be polled once the runtime is
            // shutting down, so a non-panic join error is an invariant violation.
            Err(e) => panic!("job task failed unexpectedly: {e}"),
        }
    }

    report.cancelled.extend(pending.map(|job| job.id));
    report
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::work::digest;

    /// Jobs that would take hours to finish.
    fn endless_jobs(n: u64) -> Vec<Job> {
        (0..n)
            .map(|id| Job {
                id,
                seed: id,
                rounds: u32::MAX,
            })
            .collect()
    }

    fn small_jobs(n: u32) -> Vec<Job> {
        (0..n)
            .map(|id| Job {
                id: id.into(),
                seed: u64::from(id) * 31,
                rounds: 50 + id,
            })
            .collect()
    }

    fn assert_each_job_once(report: &Report, jobs: &[Job]) {
        let mut seen = HashSet::new();
        let ids = report
            .completed
            .iter()
            .map(|(id, _)| *id)
            .chain(report.cancelled.iter().copied());
        for id in ids {
            assert!(seen.insert(id), "job {id} reported twice");
        }
        let expected: HashSet<u64> = jobs.iter().map(|j| j.id).collect();
        assert_eq!(seen, expected);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn completes_all_jobs_with_correct_digests() {
        let jobs = small_jobs(20);
        let report = process_all(jobs.clone(), 4, CancellationToken::new()).await;

        assert!(report.cancelled.is_empty());
        assert_each_job_once(&report, &jobs);
        for (id, d) in &report.completed {
            let job = jobs.iter().find(|j| j.id == *id).unwrap();
            assert_eq!(*d, digest(job), "wrong digest for job {id}");
        }
    }

    #[tokio::test]
    async fn empty_input_and_zero_rounds() {
        let report = process_all(Vec::new(), 3, CancellationToken::new()).await;
        assert_eq!(report, Report::default());

        let job = Job {
            id: 9,
            seed: 5,
            rounds: 0,
        };
        let report = process_all(vec![job.clone()], 1, CancellationToken::new()).await;
        assert_eq!(report.completed, vec![(9, digest(&job))]);
    }

    #[tokio::test]
    async fn more_workers_than_jobs() {
        let jobs = small_jobs(3);
        let report = process_all(jobs.clone(), 100, CancellationToken::new()).await;
        assert_eq!(report.completed.len(), 3);
        assert_each_job_once(&report, &jobs);
    }

    #[tokio::test]
    #[should_panic(expected = "at least 1")]
    async fn zero_workers_panics() {
        process_all(small_jobs(1), 0, CancellationToken::new()).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn never_exceeds_worker_limit() {
        const WORKERS: usize = 3;
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let run = {
            let (active, peak) = (Arc::clone(&active), Arc::clone(&peak));
            move |job: &Job, cancel: &CancellationToken| {
                let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(5));
                let out = run_job(job, cancel);
                active.fetch_sub(1, Ordering::SeqCst);
                out
            }
        };

        let jobs = small_jobs(20);
        let report = run_pool(jobs.clone(), WORKERS, CancellationToken::new(), run).await;

        assert_eq!(report.completed.len(), 20);
        assert_eq!(peak.load(Ordering::SeqCst), WORKERS);
    }

    #[tokio::test]
    async fn already_cancelled_starts_nothing() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let jobs = small_jobs(10);
        let report = process_all(jobs.clone(), 4, cancel).await;

        assert!(report.completed.is_empty());
        assert_each_job_once(&report, &jobs);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancellation_abandons_in_progress_jobs_promptly() {
        let cancel = CancellationToken::new();
        let jobs = endless_jobs(10);
        let task = tokio::spawn(process_all(jobs.clone(), 3, cancel.clone()));

        tokio::time::sleep(Duration::from_millis(50)).await;
        let cancelled_at = Instant::now();
        cancel.cancel();
        let report = tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .expect("process_all did not stop promptly")
            .unwrap();

        assert!(cancelled_at.elapsed() < Duration::from_millis(500));
        assert!(report.completed.is_empty());
        assert_each_job_once(&report, &jobs);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancellation_keeps_finished_jobs() {
        let cancel = CancellationToken::new();
        let mut jobs = small_jobs(2);
        jobs.extend(endless_jobs(3).into_iter().map(|j| Job {
            id: j.id + 100,
            ..j
        }));
        let task = tokio::spawn(process_all(jobs.clone(), 5, cancel.clone()));

        tokio::time::sleep(Duration::from_millis(200)).await;
        cancel.cancel();
        let mut report = task.await.unwrap();

        report.completed.sort_unstable();
        report.cancelled.sort_unstable();
        let expected: Vec<_> = jobs[..2].iter().map(|j| (j.id, digest(j))).collect();
        assert_eq!(report.completed, expected);
        assert_eq!(report.cancelled, vec![100, 101, 102]);
    }

    /// Other tasks on a single-threaded runtime must keep running while jobs are processed.
    #[tokio::test(flavor = "current_thread")]
    async fn other_tasks_stay_responsive() {
        let cancel = CancellationToken::new();
        let work = tokio::spawn(process_all(endless_jobs(4), 4, cancel.clone()));

        let mut worst = Duration::ZERO;
        for _ in 0..20 {
            let start = Instant::now();
            tokio::time::sleep(Duration::from_millis(5)).await;
            worst = worst.max(start.elapsed());
        }
        cancel.cancel();
        work.await.unwrap();

        assert!(
            worst < Duration::from_millis(100),
            "a 5ms sleep took {worst:?}"
        );
    }

    /// Dropping the future must stop the blocking work; otherwise dropping the runtime (which
    /// waits for blocking tasks) would hang.
    #[test]
    fn dropping_future_stops_work() {
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .build()
                .unwrap();
            let outcome = rt.block_on(async {
                let work = process_all(endless_jobs(4), 2, CancellationToken::new());
                tokio::time::timeout(Duration::from_millis(50), work).await
            });
            assert!(outcome.is_err(), "endless jobs should not finish");
            drop(rt);
            done_tx.send(()).unwrap();
        });
        done_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("blocking work outlived the future");
    }
}
