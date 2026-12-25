//! Concurrent job processing for the digest service.

pub mod process;
pub mod work;

pub use process::process_all;
pub use tokio_util::sync::CancellationToken;
