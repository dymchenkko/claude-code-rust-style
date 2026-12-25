//! Integration tests for `process_all`.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use jobproc::work::digest;
use jobproc::{CancellationToken, Job, Report, process_all};

/// Enough rounds that a job effectively never finishes on its own during a test.
const ENDLESS: u32 = u32::MAX;

fn jobs(count: u64, rounds: u32) -> Vec<Job> {
    (0..count).map(|id| Job { id, seed: id * 31 + 5, rounds }).collect()
}

/// Asserts that every job id appears exactly once across the two report lists.
fn assert_partition(report: &Report, jobs: &[Job]) {
    let mut seen = HashSet::new();
    for id in report.completed.iter().map(|(id, _)| id).chain(&report.cancelled) {
        assert!(seen.insert(*id), "job {id} reported twice");
    }
    let all: HashSet<u64> = jobs.iter().map(|j| j.id).collect();
    assert_eq!(seen, all);
}

#[tokio::test]
async fn completes_all_jobs_with_correct_digests() {
    let jobs = jobs(20, 500);
    let report = process_all(jobs.clone(), 4, CancellationToken::new()).await;

    assert!(report.cancelled.is_empty());
    assert_partition(&report, &jobs);
    for job in &jobs {
        assert!(report.completed.contains(&(job.id, digest(job))), "wrong digest for {}", job.id);
    }
}

#[tokio::test]
async fn single_worker_and_more_workers_than_jobs() {
    let jobs = jobs(5, 100);
    for workers in [1, 64] {
        let report = process_all(jobs.clone(), workers, CancellationToken::new()).await;
        assert!(report.cancelled.is_empty());
        assert_partition(&report, &jobs);
    }
}

#[tokio::test]
async fn empty_and_zero_round_jobs() {
    let report = process_all(Vec::new(), 3, CancellationToken::new()).await;
    assert_eq!(report, Report::default());

    let jobs = vec![Job { id: 9, seed: 1, rounds: 0 }];
    let report = process_all(jobs.clone(), 1, CancellationToken::new()).await;
    assert_eq!(report.completed, vec![(9, digest(&jobs[0]))]);
}

#[tokio::test]
async fn already_cancelled_starts_nothing() {
    let jobs = jobs(10, 1_000);
    let cancel = CancellationToken::new();
    cancel.cancel();

    let report = process_all(jobs.clone(), 3, cancel).await;

    assert!(report.completed.is_empty());
    assert_partition(&report, &jobs);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancellation_stops_in_flight_jobs_promptly() {
    let jobs = jobs(10, ENDLESS);
    let cancel = CancellationToken::new();
    let handle = tokio::spawn(process_all(jobs.clone(), 3, cancel.clone()));

    tokio::time::sleep(Duration::from_millis(50)).await;
    let cancelled_at = Instant::now();
    cancel.cancel();
    let report = tokio::time::timeout(Duration::from_secs(5), handle)
        .await
        .expect("process_all did not stop after cancellation")
        .unwrap();

    assert!(cancelled_at.elapsed() < Duration::from_millis(500));
    assert!(report.completed.is_empty());
    assert_partition(&report, &jobs);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn finished_jobs_are_kept_when_cancelled_later() {
    // A quick job alongside endless ones: it must be reported as completed.
    let mut jobs = jobs(3, ENDLESS);
    jobs.push(Job { id: 100, seed: 3, rounds: 10 });
    let quick = jobs[3].clone();
    let cancel = CancellationToken::new();
    let handle = tokio::spawn(process_all(jobs.clone(), jobs.len(), cancel.clone()));

    tokio::time::sleep(Duration::from_millis(100)).await;
    cancel.cancel();
    let report = handle.await.unwrap();

    assert_eq!(report.completed, vec![(quick.id, digest(&quick))]);
    assert_partition(&report, &jobs);
}

#[tokio::test(flavor = "current_thread")]
async fn other_tasks_stay_responsive() {
    // On a single-threaded runtime, any CPU work done on the runtime thread would
    // starve this ticker. Track the worst delay between ticks while jobs run.
    let cancel = CancellationToken::new();
    let worker = tokio::spawn(process_all(jobs(8, ENDLESS), 8, cancel.clone()));

    let mut worst = Duration::ZERO;
    for _ in 0..50 {
        let start = Instant::now();
        tokio::time::sleep(Duration::from_millis(2)).await;
        worst = worst.max(start.elapsed());
    }
    cancel.cancel();
    let report = worker.await.unwrap();

    assert!(worst < Duration::from_millis(50), "ticker stalled for {worst:?}");
    assert_eq!(report.cancelled.len(), 8);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropping_the_future_stops_jobs_but_not_the_callers_token() {
    let cancel = CancellationToken::new();
    let fut = process_all(jobs(2, ENDLESS), 2, cancel.clone());
    // Run it briefly, then drop it via timeout.
    let result = tokio::time::timeout(Duration::from_millis(30), fut).await;
    assert!(result.is_err());
    assert!(!cancel.is_cancelled());
}

#[tokio::test]
#[should_panic(expected = "at least one worker")]
async fn zero_workers_panics() {
    let _ = process_all(jobs(1, 1), 0, CancellationToken::new()).await;
}
