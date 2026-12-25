//! Concurrent, cancellable processing of a batch of jobs.

use std::panic;

use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::work::{DigestState, Job, Report};

/// Processes `jobs` with at most `workers` jobs running at the same time.
///
/// Digest computation is CPU-bound, so each job runs on tokio's blocking
/// thread pool (via [`tokio::task::spawn_blocking`]) rather than on the async
/// worker threads. This keeps other tasks on the runtime responsive while the
/// batch is processed.
///
/// When `cancel` is cancelled, no new jobs are started and jobs in progress
/// are abandoned before their next round. The returned report lists every
/// finished job in `completed` (in no particular order) and every other job
/// in `cancelled`.
///
/// If the returned future is dropped before it resolves, jobs in progress are
/// abandoned at their next round as if `cancel` had been cancelled; `cancel`
/// itself is not affected.
///
/// A `workers` value of 0 is treated as 1.
///
/// # Panics
///
/// Must be called from within a tokio runtime. If processing a job panics,
/// the panic is propagated to the caller.
pub async fn process_all(jobs: Vec<Job>, workers: usize, cancel: CancellationToken) -> Report {
    run_jobs(jobs, workers, cancel, run_job).await
}

/// Computes the digest for `job`, checking `cancel` before every round.
///
/// Returns `None` if `cancel` was cancelled before the job finished.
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

/// Implements [`process_all`] with a pluggable job runner so that scheduling
/// can be tested independently of the digest computation.
///
/// `runner` is called on the blocking thread pool and returns `None` if the
/// job was abandoned because the token it is given was cancelled.
async fn run_jobs<F>(jobs: Vec<Job>, workers: usize, cancel: CancellationToken, runner: F) -> Report
where
    F: Fn(&Job, &CancellationToken) -> Option<u64> + Clone + Send + 'static,
{
    let workers = workers.max(1);
    // A child token lets us abandon in-progress jobs if this future is
    // dropped, without cancelling the caller's token.
    let cancel = cancel.child_token();
    let _cancel_on_drop = cancel.clone().drop_guard();

    let mut report = Report::default();
    let mut pending = jobs.into_iter();
    let mut running = JoinSet::new();

    loop {
        while running.len() < workers && !cancel.is_cancelled() {
            let Some(job) = pending.next() else { break };
            let cancel = cancel.clone();
            let runner = runner.clone();
            running.spawn_blocking(move || (job.id, runner(&job, &cancel)));
        }

        let Some(result) = running.join_next().await else {
            break;
        };
        match result {
            Ok((id, Some(digest))) => report.completed.push((id, digest)),
            Ok((id, None)) => report.cancelled.push(id),
            Err(err) => match err.try_into_panic() {
                Ok(payload) => panic::resume_unwind(payload),
                // Blocking tasks are never aborted, and the runtime only
                // cancels them when shutting down, in which case this future
                // will not be polled again.
                Err(err) => unreachable!("blocking job task failed: {err}"),
            },
        }
    }

    // Anything not started was skipped because of cancellation.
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

    fn make_jobs(count: u64, rounds: u32) -> Vec<Job> {
        (0..count)
            .map(|id| Job {
                id,
                seed: id * 7 + 1,
                rounds,
            })
            .collect()
    }

    fn sorted<T: Ord>(mut items: Vec<T>) -> Vec<T> {
        items.sort();
        items
    }

    #[tokio::test]
    async fn completes_all_jobs_with_correct_digests() {
        let jobs = make_jobs(20, 500);
        let expected: Vec<_> = jobs.iter().map(|job| (job.id, digest(job))).collect();

        let report = process_all(jobs, 4, CancellationToken::new()).await;

        assert_eq!(sorted(report.completed), expected);
        assert!(report.cancelled.is_empty());
    }

    #[tokio::test]
    async fn handles_empty_input() {
        let report = process_all(Vec::new(), 3, CancellationToken::new()).await;
        assert_eq!(report, Report::default());
    }

    #[tokio::test]
    async fn handles_zero_round_jobs() {
        let jobs = make_jobs(3, 0);
        let expected: Vec<_> = jobs.iter().map(|job| (job.id, digest(job))).collect();

        let report = process_all(jobs, 1, CancellationToken::new()).await;

        assert_eq!(sorted(report.completed), expected);
    }

    #[tokio::test]
    async fn treats_zero_workers_as_one() {
        let report = process_all(make_jobs(3, 10), 0, CancellationToken::new()).await;
        assert_eq!(report.completed.len(), 3);
    }

    #[tokio::test]
    async fn cancelled_before_start_runs_nothing() {
        let cancel = CancellationToken::new();
        cancel.cancel();

        let report = process_all(make_jobs(5, 1_000), 2, cancel).await;

        assert!(report.completed.is_empty());
        assert_eq!(sorted(report.cancelled), vec![0, 1, 2, 3, 4]);
    }

    #[tokio::test]
    async fn cancellation_stops_in_progress_jobs_promptly() {
        // Each job would take far longer than the test timeout to finish.
        let jobs = make_jobs(10, u32::MAX);
        let cancel = CancellationToken::new();
        let handle = tokio::spawn(process_all(jobs, 3, cancel.clone()));

        tokio::time::sleep(Duration::from_millis(50)).await;
        let cancelled_at = Instant::now();
        cancel.cancel();
        let report = tokio::time::timeout(Duration::from_secs(2), handle)
            .await
            .expect("process_all did not stop promptly after cancellation")
            .unwrap();

        assert!(cancelled_at.elapsed() < Duration::from_millis(500));
        assert!(report.completed.is_empty());
        assert_eq!(sorted(report.cancelled), (0..10).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn every_job_is_reported_exactly_once_when_cancelled_midway() {
        let jobs = make_jobs(200, 200);
        let cancel = CancellationToken::new();
        let handle = tokio::spawn(process_all(jobs.clone(), 4, cancel.clone()));

        tokio::time::sleep(Duration::from_millis(20)).await;
        cancel.cancel();
        let report = handle.await.unwrap();

        for &(id, value) in &report.completed {
            assert_eq!(value, digest(&jobs[id as usize]));
        }
        let mut ids: Vec<u64> = report.completed.iter().map(|&(id, _)| id).collect();
        ids.extend(&report.cancelled);
        assert_eq!(sorted(ids), (0..200).collect::<Vec<_>>());
        assert!(!report.cancelled.is_empty());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn never_exceeds_worker_limit_and_uses_it() {
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let runner = {
            let active = Arc::clone(&active);
            let peak = Arc::clone(&peak);
            move |job: &Job, _: &CancellationToken| {
                let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(20));
                active.fetch_sub(1, Ordering::SeqCst);
                Some(job.id)
            }
        };

        let report = run_jobs(make_jobs(12, 1), 3, CancellationToken::new(), runner).await;

        assert_eq!(report.completed.len(), 12);
        assert_eq!(peak.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn dropping_future_abandons_in_progress_jobs() {
        let observed_cancel = Arc::new(AtomicUsize::new(0));
        let runner = {
            let observed_cancel = Arc::clone(&observed_cancel);
            move |_: &Job, cancel: &CancellationToken| {
                while !cancel.is_cancelled() {
                    thread::sleep(Duration::from_millis(1));
                }
                observed_cancel.fetch_add(1, Ordering::SeqCst);
                None
            }
        };
        let caller_token = CancellationToken::new();

        let run = run_jobs(make_jobs(4, 1), 2, caller_token.clone(), runner);
        let _ = tokio::time::timeout(Duration::from_millis(30), run).await;

        let deadline = Instant::now() + Duration::from_secs(2);
        while observed_cancel.load(Ordering::SeqCst) < 2 {
            assert!(Instant::now() < deadline, "jobs were not abandoned");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(!caller_token.is_cancelled());
    }

    /// Runs on a single-threaded runtime, the worst case for starvation: if
    /// job processing ran on the async worker thread, the ticker task could
    /// not run until all jobs were done.
    #[tokio::test(flavor = "current_thread")]
    async fn other_tasks_stay_responsive() {
        let jobs = make_jobs(8, 20_000);
        let done = CancellationToken::new();

        let ticker = tokio::spawn({
            let done = done.clone();
            async move {
                let mut worst_gap = Duration::ZERO;
                let mut ticks = 0;
                let mut last = Instant::now();
                while !done.is_cancelled() {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                    worst_gap = worst_gap.max(last.elapsed());
                    last = Instant::now();
                    ticks += 1;
                }
                (ticks, worst_gap)
            }
        });

        let started = Instant::now();
        let report = process_all(jobs, 4, CancellationToken::new()).await;
        let elapsed = started.elapsed();
        done.cancel();
        let (ticks, worst_gap) = ticker.await.unwrap();

        assert_eq!(report.completed.len(), 8);
        let unique: HashSet<_> = report.completed.iter().map(|&(id, _)| id).collect();
        assert_eq!(unique.len(), 8);
        assert!(
            elapsed > Duration::from_millis(50),
            "workload too small to be meaningful: {elapsed:?}"
        );
        assert!(ticks > 1, "ticker ran only {ticks} times in {elapsed:?}");
        assert!(
            worst_gap < Duration::from_millis(100),
            "ticker stalled for {worst_gap:?}"
        );
    }
}
