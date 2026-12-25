//! An embeddable key-value store.

mod batch;
pub mod clock;
mod persist;
mod shared;
pub mod store;

pub use batch::{ApplyError, Batch};
pub use persist::LoadError;
pub use shared::SharedStore;
pub use store::Store;
