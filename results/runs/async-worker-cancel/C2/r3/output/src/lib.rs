//! Concurrent job processing for the digest service.
//!
//! The entry point is [`process_all`], which runs a batch of [`Job`]s with bounded
//! concurrency and cooperative cancellation, and resolves to a [`Report`].

mod process;
pub mod work;

pub use process::process_all;
pub use tokio_util::sync::CancellationToken;
pub use work::{Job, Report};
