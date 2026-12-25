//! An embeddable key-value store.

mod batch;
pub mod clock;
mod persist;
pub mod store;

pub use batch::{ApplyError, Batch};
pub use persist::LoadError;
pub use store::Store;
