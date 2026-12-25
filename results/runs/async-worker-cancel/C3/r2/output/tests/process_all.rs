//! Integration tests for `process_all`.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use jobproc::work::{Job, digest};
use jobproc::{CancellationToken, process_all};

/// Enough rounds that a job runs far longer than any test, so it only ends via cancellation.
const ENDLESS: u32 = u32::MAX;

/// Generous upper bound for "promptly"; a round takes microseconds, so real latency is tiny.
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

fn ids(list: impl IntoIterator<Item = u64>) -> BTreeSet<u64> {
    list.into_iter().collect()
}

#[tokio::test(flavor = "current_thread")]
async fn completes_all_jobs_with_correct_digests() {
    for workers in [1, 3, 64] {
        let input = jobs(10, 200);
        let expected: BTreeSet<(u64, u64)> = input.iter().map(|j| (j.id, digest(j))).collect();

        let report = process_all(input, workers, CancellationToken::new()).await;

        assert!(report.cancelled.is_empty(), "workers={workers}");
        assert_eq!(
            report.completed.len(),
            10,
            "no duplicates, workers={workers}"
        );
        assert_eq!(
            report.completed.into_iter().collect::<BTreeSet<_>>(),
            expected
        );
    }
}

#[tokio::test]
async fn empty_batch_yields_empty_report() {
    let report = process_all(Vec::new(), 4, CancellationToken::new()).await;
    assert!(report.completed.is_empty());
    assert!(report.cancelled.is_empty());
}

#[tokio::test]
async fn zero_round_jobs_complete() {
    let input = jobs(3, 0);
    let expected: BTreeSet<_> = input.iter().map(|j| (j.id, digest(j))).collect();
    let report = process_all(input, 2, CancellationToken::new()).await;
    assert_eq!(
        report.completed.into_iter().collect::<BTreeSet<_>>(),
        expected
    );
}

#[tokio::test]
async fn already_cancelled_starts_nothing() {
    let cancel = CancellationToken::new();
    cancel.cancel();

    let report = process_all(jobs(5, ENDLESS), 2, cancel).await;

    assert!(report.completed.is_empty());
    assert_eq!(ids(report.cancelled), ids(0..5));
}

#[tokio::test(flavor = "current_thread")]
async fn cancellation_stops_running_and_pending_jobs_promptly() {
    let cancel = CancellationToken::new();
    // Two quick jobs that finish before cancellation, then endless ones.
    let mut input = jobs(2, 10);
    input.extend((10..20).map(|id| Job {
        id,
        seed: id,
        rounds: ENDLESS,
    }));

    let handle = tokio::spawn(process_all(input, 3, cancel.clone()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let cancelled_at = Instant::now();
    cancel.cancel();

    let report = tokio::time::timeout(PROMPT, handle)
        .await
        .expect("process_all did not stop promptly after cancellation")
        .expect("process_all panicked");
    assert!(cancelled_at.elapsed() < PROMPT);

    assert_eq!(ids(report.completed.iter().map(|&(id, _)| id)), ids(0..2));
    assert_eq!(ids(report.cancelled.iter().copied()), ids(10..20));
    assert_eq!(report.cancelled.len(), 10, "no duplicates");
}

#[tokio::test(flavor = "current_thread")]
async fn other_tasks_stay_responsive_on_single_threaded_runtime() {
    let cancel = CancellationToken::new();
    let work = tokio::spawn(process_all(jobs(4, ENDLESS), 4, cancel.clone()));

    // A latency-sensitive task sharing the only runtime thread with process_all.
    let tick = Duration::from_millis(5);
    let mut worst = Duration::ZERO;
    for _ in 0..40 {
        let start = Instant::now();
        tokio::time::sleep(tick).await;
        worst = worst.max(start.elapsed().saturating_sub(tick));
    }

    cancel.cancel();
    let report = tokio::time::timeout(PROMPT, work).await.unwrap().unwrap();
    assert_eq!(ids(report.cancelled), ids(0..4));
    assert!(
        worst < Duration::from_millis(100),
        "runtime starved: worst lateness {worst:?}"
    );
}

#[tokio::test]
async fn dropping_the_future_does_not_cancel_callers_token() {
    let cancel = CancellationToken::new();
    let work = tokio::spawn(process_all(jobs(2, ENDLESS), 2, cancel.clone()));
    tokio::time::sleep(Duration::from_millis(20)).await;
    work.abort();
    let _ = work.await;
    assert!(!cancel.is_cancelled());
}

#[tokio::test]
#[should_panic(expected = "at least one worker")]
async fn zero_workers_panics() {
    let _ = process_all(jobs(1, 1), 0, CancellationToken::new()).await;
}
