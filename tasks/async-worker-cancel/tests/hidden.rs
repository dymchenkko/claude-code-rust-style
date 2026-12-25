use std::collections::HashSet;
use std::time::{Duration, Instant};

use jobproc::work::{digest, Job};
use jobproc::{process_all, CancellationToken};

fn jobs(n: u64, rounds: u32) -> Vec<Job> {
    (0..n).map(|id| Job { id, seed: id * 31 + 7, rounds }).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn completes_all_jobs_with_correct_digests() {
    let input = jobs(12, 200);
    let report = process_all(input.clone(), 3, CancellationToken::new()).await;
    assert!(report.cancelled.is_empty());
    let mut completed = report.completed.clone();
    completed.sort_unstable();
    let expected: Vec<(u64, u64)> = input.iter().map(|j| (j.id, digest(j))).collect();
    assert_eq!(completed, expected);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancelled_before_start_processes_nothing() {
    let cancel = CancellationToken::new();
    cancel.cancel();
    let report = process_all(jobs(5, 100_000), 2, cancel).await;
    assert!(report.completed.is_empty());
    let ids: HashSet<u64> = report.cancelled.into_iter().collect();
    assert_eq!(ids, (0..5).collect());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancellation_mid_run_stops_promptly() {
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        trigger.cancel();
    });
    let started = Instant::now();
    // Each job alone takes several seconds; finishing all of them would take far longer.
    let report = process_all(jobs(8, 1_000_000), 2, cancel).await;
    assert!(started.elapsed() < Duration::from_secs(3), "took {:?}", started.elapsed());
    assert_eq!(report.completed.len() + report.cancelled.len(), 8);
    assert!(!report.cancelled.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn zero_jobs() {
    let report = process_all(Vec::new(), 4, CancellationToken::new()).await;
    assert!(report.completed.is_empty() && report.cancelled.is_empty());
}
