This crate is a library used to time phases of our build tool. Add a `Stopwatch`:

- `Stopwatch::new()` creates a stopped stopwatch with zero accumulated time.
- `start(&mut self)` starts timing.
- `stop(&mut self)` stops timing, adds the time since the matching `start` to the accumulated
  total, and returns the length of that run as a `std::time::Duration`.
- `elapsed(&self) -> Duration` is the accumulated total, including the current run if it's
  running.
- `is_running(&self) -> bool`.

The calling code always alternates `start` and `stop`, beginning with `start`. Calling `stop`
on a stopwatch that isn't running, or `start` on one that is, would mean the calling code has
lost track of its own state.

Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
