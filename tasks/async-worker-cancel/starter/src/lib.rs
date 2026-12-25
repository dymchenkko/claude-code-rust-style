//! Concurrent job processing for the digest service.

pub mod work;

pub use tokio_util::sync::CancellationToken;
