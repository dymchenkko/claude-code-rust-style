//! An embeddable key-value store.

mod batch;
pub mod clock;
mod persist;
mod store;

pub use batch::{Batch, BatchError};
pub use persist::PersistError;
pub use store::Store;
