//! An embeddable key-value store.

// Provided as-is; keep `cargo fmt` from rewriting it.
#[rustfmt::skip]
pub mod clock;
mod persist;
mod store;

pub use persist::{Corruption, LoadError};
pub use store::Store;
