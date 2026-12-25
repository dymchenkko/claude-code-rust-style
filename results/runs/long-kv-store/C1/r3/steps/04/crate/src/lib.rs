//! An embeddable key-value store.

pub mod clock;
mod shared;
mod store;

pub use shared::SharedStore;
pub use store::{ApplyError, Batch, Corruption, LoadError, Store};
