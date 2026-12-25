//! Concurrent job processing for the digest service.

pub mod work;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

pub use tokio_util::sync::CancellationToken;

use work::{DigestState, Job, Report};

/// Processes `jobs` with at most `workers` running at once, until all are done or `cancel`
/// is cancelled.
///
/// The digest computation is CPU-bound, so it runs on tokio's blocking thread pool rather than
/// on the async worker threads; other tasks on the runtime stay responsive (this works on a
/// `current_thread` runtime too). The returned future only waits on the workers.
///
/// On cancellation no new jobs are started and in-progress jobs are abandoned before their
/// next round. Every job that did not finish is listed in `report.cancelled`.
///
/// If the returned future is dropped before completion, the in-flight jobs are cancelled too.
///
/// # Panics
///
/// Panics if `workers` is 0, or if called outside a tokio runtime.
pub async fn process_all(jobs: Vec<Job>, workers: usize, cancel: CancellationToken) -> Report {
    process_all_with(jobs, workers, cancel, run_job).await
}

/// Runs one job, checking for cancellation before every round. Returns `None` if cancelled.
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

/// The scheduling logic behind [`process_all`], generic over how a single job is run so it can
/// be tested with instrumented job runners.
async fn process_all_with<F>(
    jobs: Vec<Job>,
    workers: usize,
    cancel: CancellationToken,
    run: F,
) -> Report
where
    F: Fn(&Job, &CancellationToken) -> Option<u64> + Send + Sync + 'static,
{
    assert!(workers >= 1, "process_all requires at least one worker");

    // A child token lets us stop the blocking workers if this future is dropped, without
    // cancelling the caller's token.
    let cancel = cancel.child_token();
    let _stop_on_drop = cancel.clone().drop_guard();

    let n_workers = workers.min(jobs.len());
    let queue = Arc::new(Mutex::new(VecDeque::from(jobs)));
    let run = Arc::new(run);

    let handles: Vec<_> = (0..n_workers)
        .map(|_| {
            let queue = Arc::clone(&queue);
            let cancel = cancel.clone();
            let run = Arc::clone(&run);
            tokio::task::spawn_blocking(move || {
                let mut report = Report::default();
                loop {
                    if cancel.is_cancelled() {
                        break;
                    }
                    let Some(job) = queue.lock().unwrap().pop_front() else {
                        break;
                    };
                    match run(&job, &cancel) {
                        Some(digest) => report.completed.push((job.id, digest)),
                        None => report.cancelled.push(job.id),
                    }
                }
                report
            })
        })
        .collect();

    let mut report = Report::default();
    for handle in handles {
        match handle.await {
            Ok(part) => {
                report.completed.extend(part.completed);
                report.cancelled.extend(part.cancelled);
            }
            Err(err) if err.is_panic() => std::panic::resume_unwind(err.into_panic()),
            Err(err) => panic!("job worker failed: {err}"),
        }
    }

    // Anything still queued was never started.
    report
        .cancelled
        .extend(queue.lock().unwrap().drain(..).map(|job| job.id));
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};
    use work::digest;

    fn jobs(n: u64, rounds: u32) -> Vec<Job> {
        (0..n)
            .map(|id| Job { id, seed: id * 7919 + 1, rounds })
            .collect()
    }

    fn sorted(mut v: Vec<u64>) -> Vec<u64> {
        v.sort_unstable();
        v
    }

    #[tokio::test]
    async fn completes_all_jobs_with_correct_digests() {
        let input = jobs(20, 50);
        let report = process_all(input.clone(), 4, CancellationToken::new()).await;

        assert!(report.cancelled.is_empty());
        let mut completed = report.completed;
        completed.sort_unstable();
        let expected: Vec<_> = input.iter().map(|j| (j.id, digest(j))).collect();
        assert_eq!(completed, expected);
    }

    #[tokio::test]
    async fn empty_input_and_more_workers_than_jobs() {
        let report = process_all(Vec::new(), 3, CancellationToken::new()).await;
        assert_eq!(report, Report::default());

        let input = jobs(2, 10);
        let report = process_all(input.clone(), 100, CancellationToken::new()).await;
        assert_eq!(report.completed.len(), 2);
        assert!(report.cancelled.is_empty());
    }

    #[tokio::test]
    async fn single_worker_and_zero_rounds() {
        let input = vec![Job { id: 9, seed: 3, rounds: 0 }, Job { id: 4, seed: 5, rounds: 7 }];
        let report = process_all(input.clone(), 1, CancellationToken::new()).await;
        let mut completed = report.completed;
        completed.sort_unstable();
        assert_eq!(completed, vec![(4, digest(&input[1])), (9, digest(&input[0]))]);
    }

    #[tokio::test]
    async fn already_cancelled_runs_nothing() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let report = process_all(jobs(10, 1_000), 3, cancel).await;
        assert!(report.completed.is_empty());
        assert_eq!(sorted(report.cancelled), (0..10).collect::<Vec<_>>());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn never_exceeds_worker_limit() {
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let (a, p) = (Arc::clone(&active), Arc::clone(&peak));
        let report = process_all_with(jobs(30, 0), 3, CancellationToken::new(), move |job, _| {
            let now = a.fetch_add(1, Ordering::SeqCst) + 1;
            p.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(5));
            a.fetch_sub(1, Ordering::SeqCst);
            Some(job.id)
        })
        .await;
        assert_eq!(report.completed.len(), 30);
        // With 30 sleeping jobs the pool should actually reach the limit, and never pass it.
        assert_eq!(peak.load(Ordering::SeqCst), 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancellation_stops_promptly_and_accounts_for_every_job() {
        // Each job takes far longer than the test should (~1M rounds ≈ seconds).
        let input = jobs(8, 1_000_000);
        let cancel = CancellationToken::new();
        let task = tokio::spawn(process_all(input, 2, cancel.clone()));

        tokio::time::sleep(Duration::from_millis(50)).await;
        let start = Instant::now();
        cancel.cancel();
        let report = tokio::time::timeout(Duration::from_secs(1), task)
            .await
            .expect("process_all did not stop promptly after cancellation")
            .unwrap();
        assert!(start.elapsed() < Duration::from_millis(500));

        assert!(report.completed.is_empty());
        assert_eq!(sorted(report.cancelled), (0..8).collect::<Vec<_>>());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancellation_mid_batch_keeps_finished_jobs() {
        // Short jobs first, then long ones: cancel once the short ones are done.
        let mut input = jobs(4, 10);
        input.extend((4..8).map(|id| Job { id, seed: id, rounds: 1_000_000 }));
        let expected_done: Vec<_> = input[..4].iter().map(|j| (j.id, digest(j))).collect();

        let cancel = CancellationToken::new();
        let task = tokio::spawn(process_all(input, 1, cancel.clone()));
        tokio::time::sleep(Duration::from_millis(100)).await;
        cancel.cancel();
        let report = tokio::time::timeout(Duration::from_secs(1), task).await.unwrap().unwrap();

        let mut completed = report.completed;
        completed.sort_unstable();
        assert_eq!(completed, expected_done);
        assert_eq!(sorted(report.cancelled), vec![4, 5, 6, 7]);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn runtime_stays_responsive_on_current_thread() {
        let cancel = CancellationToken::new();
        let work = tokio::spawn(process_all(jobs(4, 1_000_000), 4, cancel.clone()));

        // A latency-sensitive task on the same (single-threaded) runtime.
        let mut worst = Duration::ZERO;
        for _ in 0..20 {
            let t = Instant::now();
            tokio::time::sleep(Duration::from_millis(5)).await;
            worst = worst.max(t.elapsed());
        }
        cancel.cancel();
        let report = work.await.unwrap();
        assert_eq!(report.cancelled.len(), 4);
        assert!(worst < Duration::from_millis(100), "ticker stalled for {worst:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn dropping_the_future_stops_workers() {
        let running = Arc::new(AtomicUsize::new(0));
        let r = Arc::clone(&running);
        let fut = process_all_with(jobs(2, 0), 2, CancellationToken::new(), move |_, cancel| {
            r.fetch_add(1, Ordering::SeqCst);
            while !cancel.is_cancelled() {
                std::thread::sleep(Duration::from_millis(1));
            }
            r.fetch_sub(1, Ordering::SeqCst);
            None
        });
        let _ = tokio::time::timeout(Duration::from_millis(50), fut).await;
        let deadline = Instant::now() + Duration::from_secs(1);
        while running.load(Ordering::SeqCst) != 0 {
            assert!(Instant::now() < deadline, "workers kept running after drop");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}
