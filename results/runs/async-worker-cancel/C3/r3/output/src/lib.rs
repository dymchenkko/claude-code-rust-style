//! Concurrent job processing for the digest service.
//!
//! [`process_all`] runs a batch of [`work::Job`]s with bounded concurrency and
//! cooperative cancellation, and collects the outcome in a [`work::Report`].
//!
//! Digest rounds are pure CPU work, so jobs run on tokio's blocking thread pool
//! rather than on the async worker threads. This keeps other tasks on the same
//! runtime responsive, including on a current-thread runtime.

mod process;
pub mod work;

#[doc(inline)]
pub use process::process_all;
pub use tokio_util::sync::CancellationToken;
