//! An embeddable key-value store.

pub mod clock;
mod persist;
pub mod store;

pub use persist::LoadError;
pub use store::Store;
