This crate is a library. `src/fetcher.rs` (don't change it) defines a `Fetcher` trait that
downloads one URL, the `FetchError` it can fail with, and `FetchOptions`. Applications supply
their own `Fetcher` implementations (an HTTP client in production, fakes in tests).

Add a public function `fetch_all` that callers `.await`. It takes a reference to a fetcher, the
URLs as `&[&str]`, and a `FetchOptions`, and resolves to one result per URL, in the same order
as the input. A successful result holds the body as a `String`.

- At most `options.concurrency` fetches are in flight at once (at least 1).
- Each attempt is limited to `options.timeout`. An attempt that fails or times out is retried,
  up to `options.retries` extra attempts per URL.
- If a URL still fails after its last attempt, its result reports the failure. Callers want to
  know whether the final failure was a timeout or an error from the fetcher, and how many
  attempts were made.

`tokio` is already a dependency. Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
