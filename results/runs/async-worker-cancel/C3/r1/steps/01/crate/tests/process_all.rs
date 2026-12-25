//! Integration tests for `process_all`.

use std::time::{Duration, Instant};

use jobproc::work::{Job, Report, digest};
use jobproc::{CancellationToken, process_all};

/// Enough rounds that a job takes many seconds; it can only end early via cancellation.
const ENDLESS_ROUNDS: u32 = u32::MAX;

fn jobs(count: u64, rounds: u32) -> Vec<Job> {
    (0..count).map(|id| Job { id, seed: id * 31 + 5, rounds }).collect()
}

fn sorted(mut ids: Vec<u64>) -> Vec<u64> {
    ids.sort_unstable();
    ids
}

#[tokio::test]
async fn completes_every_job_with_correct_digest() {
    let jobs = jobs(20, 200);
    let report = process_all(jobs.clone(), 3, CancellationToken::new()).await;

    assert!(report.cancelled.is_empty());
    let mut completed = report.completed;
    completed.sort_unstable();
    let expected: Vec<_> = jobs.iter().map(|j| (j.id, digest(j))).collect();
    assert_eq!(completed, expected);
}

#[tokio::test]
async fn handles_empty_batch_and_zero_rounds() {
    let report = process_all(Vec::new(), 1, CancellationToken::new()).await;
    assert_eq!(report, Report::default());

    let job = Job { id: 9, seed: 1, rounds: 0 };
    let report = process_all(vec![job.clone()], 4, CancellationToken::new()).await;
    assert_eq!(report.completed, vec![(9, digest(&job))]);
}

#[tokio::test]
async fn pre_cancelled_token_runs_nothing() {
    let cancel = CancellationToken::new();
    cancel.cancel();
    let report = process_all(jobs(5, 100), 2, cancel).await;

    assert!(report.completed.is_empty());
    assert_eq!(sorted(report.cancelled), vec![0, 1, 2, 3, 4]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancellation_stops_in_progress_and_queued_jobs_promptly() {
    let cancel = CancellationToken::new();
    let handle = tokio::spawn(process_all(jobs(6, ENDLESS_ROUNDS), 2, cancel.clone()));

    tokio::time::sleep(Duration::from_millis(50)).await;
    let cancelled_at = Instant::now();
    cancel.cancel();
    let report = tokio::time::timeout(Duration::from_secs(2), handle)
        .await
        .expect("process_all did not stop promptly after cancellation")
        .unwrap();

    assert!(cancelled_at.elapsed() < Duration::from_secs(1));
    assert!(report.completed.is_empty());
    assert_eq!(sorted(report.cancelled), vec![0, 1, 2, 3, 4, 5]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancellation_keeps_finished_results() {
    // Short jobs finish quickly; the endless one keeps the batch alive until cancelled.
    let mut batch = jobs(4, 10);
    batch.push(Job { id: 99, seed: 3, rounds: ENDLESS_ROUNDS });
    let short: Vec<_> = batch[..4].iter().map(|j| (j.id, digest(j))).collect();

    let cancel = CancellationToken::new();
    let handle = tokio::spawn(process_all(batch, 2, cancel.clone()));
    tokio::time::sleep(Duration::from_millis(200)).await;
    cancel.cancel();
    let report = handle.await.unwrap();

    let mut completed = report.completed;
    completed.sort_unstable();
    assert_eq!(completed, short);
    assert_eq!(report.cancelled, vec![99]);
}

#[tokio::test(flavor = "current_thread")]
async fn other_tasks_stay_responsive() {
    // A single-threaded runtime is the worst case: any CPU work on the async
    // thread would directly delay the ticker.
    let cancel = CancellationToken::new();
    let handle = tokio::spawn(process_all(jobs(4, ENDLESS_ROUNDS), 4, cancel.clone()));

    let mut worst = Duration::ZERO;
    for _ in 0..20 {
        let start = Instant::now();
        tokio::time::sleep(Duration::from_millis(5)).await;
        worst = worst.max(start.elapsed());
    }
    cancel.cancel();
    let report = handle.await.unwrap();

    assert!(worst < Duration::from_millis(100), "ticker stalled for {worst:?}");
    assert_eq!(report.cancelled.len(), 4);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropping_the_future_does_not_cancel_callers_token() {
    let cancel = CancellationToken::new();
    let fut = process_all(jobs(2, ENDLESS_ROUNDS), 2, cancel.clone());
    let _ = tokio::time::timeout(Duration::from_millis(20), fut).await;
    assert!(!cancel.is_cancelled());
}
