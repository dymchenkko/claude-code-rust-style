//! Concurrent job processing for the digest service.
//!
//! [`process_all`] runs a batch of [`work::Job`]s with bounded concurrency and
//! cooperative cancellation, producing a [`work::Report`].

mod process;
pub mod work;

#[doc(inline)]
pub use process::process_all;
pub use tokio_util::sync::CancellationToken;
