//! Concurrent job processing for the digest service.

pub mod work;

pub use tokio_util::sync::CancellationToken;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use tokio::task::JoinSet;

use work::{DigestState, Job, Report};

/// Processes `jobs` with up to `workers` jobs running at the same time.
///
/// Digest computation is CPU-bound, so it runs on tokio's blocking thread pool
/// (`spawn_blocking`) rather than on the async worker threads; other tasks on
/// the runtime stay responsive, even on a current-thread runtime.
///
/// When `cancel` is cancelled, no new jobs are started, in-progress jobs are
/// abandoned before their next round, and the returned future resolves
/// without waiting for the worker threads to wind down. Every job that did not
/// finish is listed in [`Report::cancelled`].
///
/// Dropping the returned future also stops the workers.
///
/// # Panics
///
/// Panics if `workers` is 0, or re-raises a panic from a worker thread.
pub async fn process_all(jobs: Vec<Job>, workers: usize, cancel: CancellationToken) -> Report {
    run(jobs, workers, cancel, Arc::new(run_job)).await
}

/// Runs one job, checking for cancellation before every round.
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

type JobFn = dyn Fn(&Job, &CancellationToken) -> Option<u64> + Send + Sync;

struct Shared {
    /// Jobs not yet started, tagged with their index into `ids`.
    queue: VecDeque<(usize, Job)>,
    /// Digest of each finished job, by index.
    results: Vec<Option<u64>>,
    /// Set once the report has been built; later results are discarded so
    /// the report stays consistent.
    closed: bool,
}

async fn run(
    jobs: Vec<Job>,
    workers: usize,
    cancel: CancellationToken,
    job_fn: Arc<JobFn>,
) -> Report {
    assert!(workers >= 1, "process_all requires at least one worker");

    // A child token lets us stop our own workers (on drop, or on a worker
    // panic) without cancelling the caller's token.
    let token = cancel.child_token();
    let _stop_workers_on_exit = token.clone().drop_guard();

    let ids: Vec<u64> = jobs.iter().map(|j| j.id).collect();
    let shared = Arc::new(Mutex::new(Shared {
        results: vec![None; jobs.len()],
        queue: jobs.into_iter().enumerate().collect(),
        closed: false,
    }));

    let mut set = JoinSet::new();
    for _ in 0..workers.min(ids.len()) {
        let shared = Arc::clone(&shared);
        let token = token.clone();
        let job_fn = Arc::clone(&job_fn);
        set.spawn_blocking(move || worker(&shared, &token, &*job_fn));
    }

    let mut panic = None;
    tokio::select! {
        biased;
        _ = token.cancelled() => {}
        _ = async {
            while let Some(res) = set.join_next().await {
                if let Err(err) = res
                    && err.is_panic() {
                        panic = Some(err.into_panic());
                        return;
                    }
            }
        } => {}
    }

    let report = {
        let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
        s.closed = true;
        let mut report = Report::default();
        for (id, result) in ids.into_iter().zip(&s.results) {
            match result {
                Some(digest) => report.completed.push((id, *digest)),
                None => report.cancelled.push(id),
            }
        }
        report
    };

    if let Some(payload) = panic {
        token.cancel();
        std::panic::resume_unwind(payload);
    }
    report
}

fn worker(shared: &Mutex<Shared>, token: &CancellationToken, job_fn: &JobFn) {
    loop {
        let (idx, job) = {
            let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
            if s.closed || token.is_cancelled() {
                return;
            }
            match s.queue.pop_front() {
                Some(next) => next,
                None => return,
            }
        };
        let Some(digest) = job_fn(&job, token) else {
            return;
        };
        let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
        if s.closed {
            return;
        }
        s.results[idx] = Some(digest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};
    use work::digest;

    fn jobs(n: u64, rounds: u32) -> Vec<Job> {
        (0..n)
            .map(|i| Job {
                id: i,
                seed: i * 7919 + 1,
                rounds,
            })
            .collect()
    }

    fn sorted(mut v: Vec<(u64, u64)>) -> Vec<(u64, u64)> {
        v.sort();
        v
    }

    fn expected(jobs: &[Job]) -> Vec<(u64, u64)> {
        sorted(jobs.iter().map(|j| (j.id, digest(j))).collect())
    }

    #[tokio::test]
    async fn completes_all_jobs_with_correct_digests() {
        let js = jobs(20, 500);
        for workers in [1, 3, 8, 100] {
            let report = process_all(js.clone(), workers, CancellationToken::new()).await;
            assert_eq!(sorted(report.completed), expected(&js), "workers={workers}");
            assert!(report.cancelled.is_empty());
        }
    }

    #[tokio::test]
    async fn empty_and_zero_round_jobs() {
        let report = process_all(vec![], 4, CancellationToken::new()).await;
        assert_eq!(report, Report::default());

        let js = jobs(3, 0);
        let report = process_all(js.clone(), 2, CancellationToken::new()).await;
        assert_eq!(sorted(report.completed), expected(&js));
    }

    #[tokio::test]
    async fn already_cancelled_runs_nothing() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let report = process_all(jobs(10, 1_000_000), 4, cancel).await;
        assert!(report.completed.is_empty());
        let mut c = report.cancelled;
        c.sort();
        assert_eq!(c, (0..10).collect::<Vec<_>>());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancellation_is_prompt_and_report_is_consistent() {
        // Some quick jobs that will finish, then long ones that won't.
        let mut js = jobs(4, 10);
        js.extend((100..110).map(|i| Job {
            id: i,
            seed: i,
            rounds: 10_000_000,
        }));
        let cancel = CancellationToken::new();
        let task = tokio::spawn(process_all(js.clone(), 3, cancel.clone()));

        tokio::time::sleep(Duration::from_millis(100)).await;
        let start = Instant::now();
        cancel.cancel();
        let report = task.await.unwrap();
        assert!(
            start.elapsed() < Duration::from_millis(100),
            "{:?}",
            start.elapsed()
        );

        // Every job is accounted for exactly once.
        let mut all: Vec<u64> = report.completed.iter().map(|c| c.0).collect();
        all.extend(&report.cancelled);
        all.sort();
        let mut ids: Vec<u64> = js.iter().map(|j| j.id).collect();
        ids.sort();
        assert_eq!(all, ids);

        // Quick jobs finished with correct digests; long ones were cancelled.
        for (id, d) in &report.completed {
            let job = js.iter().find(|j| j.id == *id).unwrap();
            assert_eq!(*d, digest(job));
        }
        for id in 100..110 {
            assert!(report.cancelled.contains(&id));
        }
    }

    #[tokio::test]
    async fn other_tasks_stay_responsive_on_current_thread_runtime() {
        let cancel = CancellationToken::new();
        let work = tokio::spawn(process_all(jobs(8, 20_000), 4, cancel.clone()));

        let mut max_gap = Duration::ZERO;
        let mut last = Instant::now();
        while !work.is_finished() {
            tokio::time::sleep(Duration::from_millis(1)).await;
            let now = Instant::now();
            max_gap = max_gap.max(now - last);
            last = now;
        }
        let report = work.await.unwrap();
        assert_eq!(report.completed.len(), 8);
        assert!(max_gap < Duration::from_millis(50), "max gap {max_gap:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn respects_worker_limit() {
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let (a, p) = (active.clone(), peak.clone());
        let job_fn: Arc<JobFn> = Arc::new(move |job, cancel| {
            let now = a.fetch_add(1, Ordering::SeqCst) + 1;
            p.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(5));
            a.fetch_sub(1, Ordering::SeqCst);
            run_job(job, cancel)
        });
        let js = jobs(30, 10);
        let report = run(js.clone(), 3, CancellationToken::new(), job_fn).await;
        assert_eq!(sorted(report.completed), expected(&js));
        assert_eq!(peak.load(Ordering::SeqCst), 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn dropping_the_future_stops_workers() {
        let started = Arc::new(AtomicUsize::new(0));
        let s = started.clone();
        let job_fn: Arc<JobFn> = Arc::new(move |job, cancel| {
            s.fetch_add(1, Ordering::SeqCst);
            run_job(job, cancel)
        });
        let cancel = CancellationToken::new();
        let task = tokio::spawn(run(jobs(50, 10_000_000), 2, cancel.clone(), job_fn));
        tokio::time::sleep(Duration::from_millis(50)).await;
        task.abort();
        let _ = task.await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        // Only the jobs that were already running were ever started, and the
        // caller's token was not cancelled.
        assert_eq!(started.load(Ordering::SeqCst), 2);
        assert!(!cancel.is_cancelled());
    }
}
