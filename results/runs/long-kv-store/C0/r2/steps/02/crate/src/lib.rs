//! An embeddable key-value store.

pub mod clock;
mod persist;
mod store;

pub use persist::PersistError;
pub use store::Store;
