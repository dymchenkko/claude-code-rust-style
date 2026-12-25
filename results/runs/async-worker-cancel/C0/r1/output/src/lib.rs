//! Concurrent job processing for the digest service.

pub mod work;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

pub use tokio_util::sync::CancellationToken;

use work::{DigestState, Job, Report};

/// Processes `jobs` with at most `workers` running at once, stopping promptly when `cancel`
/// is cancelled.
///
/// Rounds are CPU-bound, so jobs run on tokio's blocking thread pool rather than on the async
/// worker threads; other tasks on the runtime stay responsive. Each worker checks `cancel`
/// before every round, so in-progress jobs are abandoned at their next round.
///
/// Jobs that did not finish (abandoned mid-way or never started) are listed in
/// `Report::cancelled`. If the returned future is dropped before completion, the
/// workers are cancelled too.
///
/// # Panics
///
/// Panics if `workers` is 0, or re-raises a panic from a worker thread.
pub async fn process_all(jobs: Vec<Job>, workers: usize, cancel: CancellationToken) -> Report {
    assert!(workers >= 1, "workers must be at least 1");

    // A child token lets us stop the workers if this future is dropped, without
    // cancelling the caller's token.
    let cancel = cancel.child_token();
    let _stop_on_drop = cancel.clone().drop_guard();

    let n_workers = workers.min(jobs.len());
    let queue = Arc::new(Mutex::new(VecDeque::from(jobs)));

    let handles: Vec<_> = (0..n_workers)
        .map(|_| {
            let queue = Arc::clone(&queue);
            let cancel = cancel.clone();
            tokio::task::spawn_blocking(move || run_worker(&queue, &cancel))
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

    // Anything still queued was never started.
    let remaining = std::mem::take(&mut *queue.lock().unwrap_or_else(|e| e.into_inner()));
    report.cancelled.extend(remaining.into_iter().map(|job| job.id));
    report
}

/// Pulls jobs from `queue` until it is empty or `cancel` fires.
fn run_worker(queue: &Mutex<VecDeque<Job>>, cancel: &CancellationToken) -> Report {
    let mut report = Report::default();
    while !cancel.is_cancelled() {
        let Some(job) = queue.lock().unwrap_or_else(|e| e.into_inner()).pop_front() else {
            break;
        };
        match run_job(&job, cancel) {
            Some(digest) => report.completed.push((job.id, digest)),
            None => report.cancelled.push(job.id),
        }
    }
    report
}

/// Runs one job, returning `None` if it was abandoned because of cancellation.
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use work::digest;

    fn jobs(n: u64, rounds: u32) -> Vec<Job> {
        (0..n).map(|id| Job { id, seed: id * 7 + 1, rounds }).collect()
    }

    fn sorted<T: Ord>(mut v: Vec<T>) -> Vec<T> {
        v.sort();
        v
    }

    #[tokio::test]
    async fn completes_all_jobs_with_correct_digests() {
        let input = jobs(20, 50);
        for workers in [1, 3, 100] {
            let report = process_all(input.clone(), workers, CancellationToken::new()).await;
            let expected: Vec<_> = input.iter().map(|j| (j.id, digest(j))).collect();
            assert_eq!(sorted(report.completed), expected);
            assert!(report.cancelled.is_empty());
        }
    }

    #[tokio::test]
    async fn empty_input() {
        let report = process_all(Vec::new(), 4, CancellationToken::new()).await;
        assert_eq!(report, Report::default());
    }

    #[tokio::test]
    async fn zero_rounds_job_completes() {
        let job = Job { id: 9, seed: 5, rounds: 0 };
        let report = process_all(vec![job.clone()], 1, CancellationToken::new()).await;
        assert_eq!(report.completed, vec![(9, digest(&job))]);
    }

    #[tokio::test]
    async fn already_cancelled_runs_nothing() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let report = process_all(jobs(10, 1_000), 4, cancel).await;
        assert!(report.completed.is_empty());
        assert_eq!(sorted(report.cancelled), (0..10).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn cancel_stops_promptly_and_accounts_for_every_job() {
        // Far more work than could finish before cancellation.
        let input = jobs(50, 1_000_000);
        let cancel = CancellationToken::new();
        let task = tokio::spawn(process_all(input.clone(), 4, cancel.clone()));

        tokio::time::sleep(Duration::from_millis(50)).await;
        let start = Instant::now();
        cancel.cancel();
        let report = task.await.unwrap();
        assert!(start.elapsed() < Duration::from_millis(500), "took {:?}", start.elapsed());

        assert!(report.completed.is_empty());
        assert_eq!(sorted(report.cancelled), (0..50).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn cancel_midway_keeps_finished_results() {
        // Short jobs first, then long ones that cannot finish.
        let mut input = jobs(5, 10);
        input.extend((5..10).map(|id| Job { id, seed: id, rounds: u32::MAX }));
        let cancel = CancellationToken::new();
        let task = tokio::spawn(process_all(input.clone(), 1, cancel.clone()));

        tokio::time::sleep(Duration::from_millis(100)).await;
        cancel.cancel();
        let report = task.await.unwrap();

        let expected: Vec<_> = input[..5].iter().map(|j| (j.id, digest(j))).collect();
        assert_eq!(sorted(report.completed), expected);
        assert_eq!(sorted(report.cancelled), (5..10).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn respects_worker_limit() {
        // 4 jobs of duration D on 2 workers should take about 2D, not about 1D.
        let rounds = 2_000;
        let one = {
            let start = Instant::now();
            digest(&Job { id: 0, seed: 0, rounds });
            start.elapsed()
        };
        let start = Instant::now();
        let report = process_all(jobs(4, rounds), 2, CancellationToken::new()).await;
        let elapsed = start.elapsed();
        assert_eq!(report.completed.len(), 4);
        // Unbounded parallelism would take ~1x; the limit should force ~2x.
        assert!(elapsed > one.mul_f64(1.5), "elapsed {elapsed:?}, one job {one:?}");
    }

    /// Other tasks on a single-threaded runtime must keep getting scheduled.
    #[tokio::test(flavor = "current_thread")]
    async fn runtime_stays_responsive() {
        let cancel = CancellationToken::new();
        let work = tokio::spawn(process_all(jobs(8, 1_000_000), 8, cancel.clone()));

        let mut worst = Duration::ZERO;
        for _ in 0..20 {
            let start = Instant::now();
            tokio::time::sleep(Duration::from_millis(5)).await;
            worst = worst.max(start.elapsed());
        }
        cancel.cancel();
        let report = work.await.unwrap();
        assert_eq!(report.cancelled.len(), 8);
        assert!(worst < Duration::from_millis(100), "a 5ms sleep took {worst:?}");
    }

    #[tokio::test]
    async fn dropping_future_stops_workers() {
        let cancel = CancellationToken::new();
        let task = tokio::spawn(process_all(jobs(2, u32::MAX), 2, cancel.clone()));
        tokio::time::sleep(Duration::from_millis(20)).await;
        task.abort();
        let _ = task.await;
        // The caller's token is untouched; the workers stopped via the internal child token
        // (otherwise this test's runtime shutdown would hang waiting on blocking threads).
        assert!(!cancel.is_cancelled());
    }
}
