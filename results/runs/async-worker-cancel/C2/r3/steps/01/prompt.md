This crate is a library used by an async (tokio) service. `src/work.rs` (don't change it)
defines `Job`, `Report` and `DigestState`. Processing a job means creating
`DigestState::new(job.seed)`, calling `round()` on it `job.rounds` times, then calling
`finish()`. Each round is a few microseconds of pure computation, and jobs have thousands of
rounds.

Add a public function `process_all(jobs: Vec<Job>, workers: usize, cancel: CancellationToken)`
that callers `.await`, and that resolves to a `Report`:

- Process up to `workers` jobs at the same time (`workers` is at least 1).
- Put `(job.id, digest)` in `report.completed` for every finished job, in any order.
- When `cancel` is cancelled, stop promptly: start no new jobs, and abandon jobs that are in
  progress at their next round. Every job that didn't finish goes in `report.cancelled`.
- The service runs many other tasks on the same runtime, and they must stay responsive while
  `process_all` is running.

`tokio` and `tokio-util` are already dependencies. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
