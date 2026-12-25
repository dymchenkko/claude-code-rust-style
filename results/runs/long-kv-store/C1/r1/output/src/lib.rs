//! An embeddable key-value store.

// Provided as-is; keep `cargo fmt` from rewriting it.
#[rustfmt::skip]
pub mod clock;
mod batch;
mod persist;
mod shared;
mod store;

pub use batch::{ApplyError, Batch};
pub use persist::{Corruption, LoadError};
pub use shared::SharedStore;
pub use store::Store;
