//! An embeddable key-value store.

pub mod clock;
mod store;

pub use store::{LoadError, Store};
