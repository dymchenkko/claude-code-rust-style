//! Concurrent, cancellable processing of a batch of jobs.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tokio_util::sync::CancellationToken;

use crate::work::{DigestState, Job, Report};

/// Processes `jobs` with up to `workers` jobs running at the same time.
///
/// Each job's digest is computed by running `job.rounds` rounds of
/// [`DigestState`]. The returned [`Report`] lists `(id, digest)` for every job
/// that finished, in no particular order.
///
/// When `cancel` is cancelled, no new jobs are started and jobs in progress
/// are abandoned before their next round. The ids of all jobs that did not
/// finish are listed in [`Report::cancelled`].
///
/// The digest computation is CPU-bound, so it runs on tokio's blocking thread
/// pool rather than on the async worker threads; other tasks on the runtime
/// stay responsive while this future is pending. Dropping the returned future
/// before it completes stops the in-progress work as if `cancel` had been
/// cancelled.
///
/// A `workers` value of zero is treated as one.
///
/// # Panics
///
/// Panics if called outside a tokio runtime, or if processing a job panics.
pub async fn process_all(jobs: Vec<Job>, workers: usize, cancel: CancellationToken) -> Report {
    process_all_observed(jobs, workers, cancel, Arc::default()).await
}

/// Counts jobs currently in progress and the peak of that count.
#[derive(Debug, Default)]
struct Concurrency {
    active: AtomicUsize,
    peak: AtomicUsize,
}

impl Concurrency {
    fn enter(&self) {
        let now = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
    }

    fn exit(&self) {
        self.active.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Implements [`process_all`], recording job concurrency in `concurrency`.
async fn process_all_observed(
    jobs: Vec<Job>,
    workers: usize,
    cancel: CancellationToken,
    concurrency: Arc<Concurrency>,
) -> Report {
    let worker_count = workers.max(1).min(jobs.len());
    let queue = Arc::new(Mutex::new(VecDeque::from(jobs)));

    // A child token lets us stop the blocking threads when this future is
    // dropped, without cancelling the caller's token.
    let stop = cancel.child_token();
    let stop_on_drop = stop.clone().drop_guard();

    let handles: Vec<_> = (0..worker_count)
        .map(|_| {
            let queue = Arc::clone(&queue);
            let stop = stop.clone();
            let concurrency = Arc::clone(&concurrency);
            tokio::task::spawn_blocking(move || run_worker(&queue, &stop, &concurrency))
        })
        .collect();

    let mut report = Report::default();
    for handle in handles {
        match handle.await {
            Ok(partial) => {
                report.completed.extend(partial.completed);
                report.cancelled.extend(partial.cancelled);
            }
            Err(err) if err.is_panic() => std::panic::resume_unwind(err.into_panic()),
            Err(err) => panic!("job worker failed: {err}"),
        }
    }
    // All workers have exited, so there is nothing left for the guard to stop.
    stop_on_drop.disarm();

    // Jobs never started because of cancellation.
    let remaining = queue.lock().unwrap_or_else(|e| e.into_inner());
    report.cancelled.extend(remaining.iter().map(|job| job.id));
    report
}

/// Takes jobs from `queue` and processes them until it is empty or `stop` is
/// cancelled.
fn run_worker(
    queue: &Mutex<VecDeque<Job>>,
    stop: &CancellationToken,
    concurrency: &Concurrency,
) -> Report {
    let mut report = Report::default();
    while !stop.is_cancelled() {
        let Some(job) = queue.lock().unwrap_or_else(|e| e.into_inner()).pop_front() else {
            break;
        };
        concurrency.enter();
        let result = run_job(&job, stop);
        concurrency.exit();
        match result {
            Some(digest) => report.completed.push((job.id, digest)),
            None => report.cancelled.push(job.id),
        }
    }
    report
}

/// Computes the digest for `job`, or returns `None` if `stop` is cancelled
/// before the job finishes.
fn run_job(job: &Job, stop: &CancellationToken) -> Option<u64> {
    let mut state = DigestState::new(job.seed);
    for _ in 0..job.rounds {
        if stop.is_cancelled() {
            return None;
        }
        state.round();
    }
    Some(state.finish())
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

    #[tokio::test]
    async fn completes_all_jobs_with_correct_digests() {
        let jobs = make_jobs(20, 100);
        let mut expected: Vec<_> = jobs.iter().map(|job| (job.id, digest(job))).collect();

        let mut report = process_all(jobs, 4, CancellationToken::new()).await;

        report.completed.sort_unstable();
        expected.sort_unstable();
        assert_eq!(report.completed, expected);
        assert!(report.cancelled.is_empty());
    }

    #[tokio::test]
    async fn single_worker_and_excess_workers_complete_all_jobs() {
        for workers in [1, 3, 100] {
            let jobs = make_jobs(5, 10);
            let report = process_all(jobs, workers, CancellationToken::new()).await;
            assert_eq!(report.completed.len(), 5, "workers = {workers}");
            assert!(report.cancelled.is_empty());
        }
    }

    #[tokio::test]
    async fn handles_empty_input_and_zero_rounds() {
        let report = process_all(Vec::new(), 2, CancellationToken::new()).await;
        assert_eq!(report, Report::default());

        let job = Job {
            id: 9,
            seed: 3,
            rounds: 0,
        };
        let expected = digest(&job);
        let report = process_all(vec![job], 2, CancellationToken::new()).await;
        assert_eq!(report.completed, vec![(9, expected)]);
    }

    #[tokio::test]
    async fn already_cancelled_token_starts_no_jobs() {
        let cancel = CancellationToken::new();
        cancel.cancel();

        let report = process_all(make_jobs(10, 1_000_000), 4, cancel).await;

        assert!(report.completed.is_empty());
        assert_eq!(sorted(report.cancelled), (0..10).collect::<Vec<_>>());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancellation_stops_promptly_and_accounts_for_every_job() {
        // A mix of quick jobs and jobs that would take far too long to finish.
        let mut jobs = make_jobs(8, 10);
        jobs.extend((100..120).map(|id| Job {
            id,
            seed: id,
            rounds: u32::MAX,
        }));
        let all_ids: Vec<u64> = sorted(jobs.iter().map(|job| job.id).collect());
        let cancel = CancellationToken::new();

        let task = tokio::spawn(process_all(jobs, 3, cancel.clone()));
        tokio::time::sleep(Duration::from_millis(50)).await;
        let cancelled_at = Instant::now();
        cancel.cancel();
        let report = tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .expect("process_all did not stop promptly after cancellation")
            .unwrap();

        assert!(cancelled_at.elapsed() < Duration::from_secs(1));
        let mut seen: Vec<u64> = report.completed.iter().map(|&(id, _)| id).collect();
        seen.extend(&report.cancelled);
        assert_eq!(sorted(seen), all_ids);
        for &(id, digest_value) in &report.completed {
            assert!(id < 100, "long job {id} cannot have finished");
            let job = Job {
                id,
                seed: id * 7 + 1,
                rounds: 10,
            };
            assert_eq!(digest_value, digest(&job));
        }
        for id in 100..120 {
            assert!(report.cancelled.contains(&id));
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn other_tasks_stay_responsive_on_single_threaded_runtime() {
        let cancel = CancellationToken::new();
        let jobs = make_jobs(4, u32::MAX);
        let task = tokio::spawn(process_all(jobs, 4, cancel.clone()));

        // A ticker on the same (only) runtime thread must keep running.
        let mut max_gap = Duration::ZERO;
        let mut last = Instant::now();
        for _ in 0..20 {
            tokio::time::sleep(Duration::from_millis(5)).await;
            let now = Instant::now();
            max_gap = max_gap.max(now - last);
            last = now;
        }
        cancel.cancel();
        let report = tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .unwrap()
            .unwrap();

        assert!(
            max_gap < Duration::from_millis(100),
            "runtime stalled for {max_gap:?}"
        );
        assert_eq!(sorted(report.cancelled), vec![0, 1, 2, 3]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn limits_concurrency_to_worker_count() {
        for workers in [1, 3] {
            let concurrency = Arc::new(Concurrency::default());
            let report = process_all_observed(
                make_jobs(12, 2_000),
                workers,
                CancellationToken::new(),
                Arc::clone(&concurrency),
            )
            .await;

            assert_eq!(report.completed.len(), 12);
            assert_eq!(concurrency.peak.load(Ordering::SeqCst), workers);
            assert_eq!(concurrency.active.load(Ordering::SeqCst), 0);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn dropping_future_stops_workers_without_cancelling_caller_token() {
        let cancel = CancellationToken::new();
        let fut = process_all(make_jobs(2, u32::MAX), 2, cancel.clone());
        // Time out (dropping the future) while jobs are in progress.
        assert!(
            tokio::time::timeout(Duration::from_millis(20), fut)
                .await
                .is_err()
        );
        assert!(!cancel.is_cancelled());
        // If the blocking threads kept running forever, the runtime shutdown
        // at the end of this test would hang.
    }
}
