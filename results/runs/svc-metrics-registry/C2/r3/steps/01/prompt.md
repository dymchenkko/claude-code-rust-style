This crate is a library. Add three types.

`MetricsRegistry` stores named counters:

- `MetricsRegistry::new()`
- `increment(&self, name, by: u64)` adds `by` to the counter called `name`, creating it at 0
  if needed.
- `value(&self, name) -> u64` returns the counter's value (0 if it was never incremented).

`HttpLayer` and `JobRunner` record their activity into a registry:

- `HttpLayer::new(&registry)`. Its `handle_request(&self, path)` increments `http.requests`
  and `http.path.<path>` (for example `http.path./health`).
- `JobRunner::new(&registry)`. Its `run_job(&self, job_name)` increments `jobs.run` and
  `jobs.<job_name>`.

Names and paths are strings. An application creates one registry, gives it to both components
at startup, and later reads the counters from the registry. The components and the registry
are used from many threads at once. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
