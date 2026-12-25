//! An embeddable key-value store.

pub mod clock;
mod store;

pub use store::{ApplyError, Batch, Corruption, LoadError, Store};
