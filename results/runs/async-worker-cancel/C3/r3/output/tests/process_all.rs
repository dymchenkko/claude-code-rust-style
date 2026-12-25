//! Integration tests for `process_all`.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use jobproc::work::{Job, Report, digest};
use jobproc::{CancellationToken, process_all};

/// Enough rounds that a job runs for many seconds unless cancelled.
const ENDLESS_ROUNDS: u32 = u32::MAX;

/// Generous upper bound for "stops promptly"; a round takes microseconds.
const PROMPT: Duration = Duration::from_secs(2);

fn jobs(count: u64, rounds: u32) -> Vec<Job> {
    (0..count)
        .map(|id| Job {
            id,
            seed: id * 31 + 5,
            rounds,
        })
        .collect()
}

fn ids(report: &Report) -> (HashSet<u64>, HashSet<u64>) {
    let completed: HashSet<u64> = report.completed.iter().map(|&(id, _)| id).collect();
    let cancelled: HashSet<u64> = report.cancelled.iter().copied().collect();
    assert_eq!(
        completed.len(),
        report.completed.len(),
        "duplicate completed ids"
    );
    assert_eq!(
        cancelled.len(),
        report.cancelled.len(),
        "duplicate cancelled ids"
    );
    assert!(
        completed.is_disjoint(&cancelled),
        "job both completed and cancelled"
    );
    (completed, cancelled)
}

#[test]
fn future_is_send() {
    fn assert_send<T: Send>(_: &T) {}
    let fut = process_all(Vec::new(), 1, CancellationToken::new());
    assert_send(&fut);
}

#[tokio::test]
async fn completes_all_jobs_with_correct_digests() {
    let input = jobs(20, 50);
    for workers in [1, 3, 64] {
        let report = process_all(input.clone(), workers, CancellationToken::new()).await;

        let mut completed = report.completed.clone();
        completed.sort_unstable();
        let expected: Vec<_> = input.iter().map(|j| (j.id, digest(j))).collect();
        assert_eq!(completed, expected, "workers = {workers}");
        assert!(report.cancelled.is_empty());
    }
}

#[tokio::test]
async fn zero_round_jobs_complete() {
    let input = jobs(3, 0);
    let report = process_all(input.clone(), 2, CancellationToken::new()).await;
    let (completed, _) = ids(&report);
    assert_eq!(completed.len(), 3);
    for (id, d) in report.completed {
        assert_eq!(d, digest(&input[usize::try_from(id).unwrap()]));
    }
}

#[tokio::test]
async fn empty_batch_yields_empty_report() {
    let report = process_all(Vec::new(), 4, CancellationToken::new()).await;
    assert_eq!(report, Report::default());
}

#[tokio::test]
async fn already_cancelled_runs_nothing() {
    let cancel = CancellationToken::new();
    cancel.cancel();
    let report = process_all(jobs(10, ENDLESS_ROUNDS), 4, cancel).await;
    let (completed, cancelled) = ids(&report);
    assert!(completed.is_empty());
    assert_eq!(cancelled, (0..10).collect());
}

#[tokio::test]
async fn cancellation_abandons_running_jobs_promptly() {
    let cancel = CancellationToken::new();
    let task = tokio::spawn(process_all(jobs(10, ENDLESS_ROUNDS), 3, cancel.clone()));

    tokio::time::sleep(Duration::from_millis(50)).await;
    let cancelled_at = Instant::now();
    cancel.cancel();

    let report = tokio::time::timeout(PROMPT, task)
        .await
        .expect("process_all did not stop promptly after cancellation")
        .unwrap();
    assert!(cancelled_at.elapsed() < PROMPT);

    let (completed, cancelled) = ids(&report);
    assert!(completed.is_empty());
    assert_eq!(cancelled, (0..10).collect());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancellation_keeps_finished_jobs() {
    // Quick jobs first, then jobs that only end through cancellation.
    let mut input = jobs(4, 5);
    input.extend((100..104).map(|id| Job {
        id,
        seed: id,
        rounds: ENDLESS_ROUNDS,
    }));
    let cancel = CancellationToken::new();
    let task = tokio::spawn(process_all(input.clone(), 2, cancel.clone()));

    tokio::time::sleep(Duration::from_millis(200)).await;
    cancel.cancel();
    let report = tokio::time::timeout(PROMPT, task).await.unwrap().unwrap();

    let (completed, cancelled) = ids(&report);
    assert_eq!(completed, (0..4).collect());
    assert_eq!(cancelled, (100..104).collect());
    for &(id, d) in &report.completed {
        assert_eq!(d, digest(&input[usize::try_from(id).unwrap()]));
    }
}

#[tokio::test(flavor = "current_thread")]
async fn other_tasks_stay_responsive() {
    // A current-thread runtime is the worst case: any CPU work on the async
    // thread would stall the ticker below.
    let cancel = CancellationToken::new();
    let task = tokio::spawn(process_all(jobs(8, ENDLESS_ROUNDS), 4, cancel.clone()));

    let mut worst = Duration::ZERO;
    for _ in 0..100 {
        let start = Instant::now();
        tokio::time::sleep(Duration::from_millis(1)).await;
        worst = worst.max(start.elapsed());
    }
    cancel.cancel();
    let report = tokio::time::timeout(PROMPT, task).await.unwrap().unwrap();

    assert!(
        worst < Duration::from_millis(100),
        "ticker stalled for {worst:?}"
    );
    assert_eq!(report.cancelled.len(), 8);
}

#[tokio::test]
async fn dropping_the_future_does_not_cancel_callers_token() {
    let cancel = CancellationToken::new();
    let fut = process_all(jobs(2, ENDLESS_ROUNDS), 2, cancel.clone());
    let _ = tokio::time::timeout(Duration::from_millis(20), fut).await;
    assert!(!cancel.is_cancelled());
}

#[tokio::test]
#[should_panic(expected = "at least one worker")]
async fn zero_workers_panics() {
    process_all(jobs(1, 1), 0, CancellationToken::new()).await;
}
