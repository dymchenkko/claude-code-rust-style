//! An embeddable key-value store.

mod batch;
pub mod clock;
mod persist;
mod shared;
mod store;

pub use batch::{Batch, BatchError};
pub use persist::PersistError;
pub use shared::SharedStore;
pub use store::Store;
