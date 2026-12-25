//! An embeddable key-value store.
//!
//! The main entry point is [`Store`], an in-memory map from string keys to
//! byte values with optional per-key expiry. Time is supplied through the
//! [`clock::Clock`] trait so expiry can be tested deterministically.
//!
//! Groups of changes can be applied atomically as a [`Batch`]; a rejected
//! batch is reported as a [`BatchError`] and leaves the store unchanged.
//! Stores can be saved to and loaded from snapshot files; failures are
//! reported as [`PersistError`].
//!
//! To use one store from many threads, wrap it in a [`SharedStore`], a
//! cloneable handle that also counts cache hits and misses.

pub mod clock;
mod shared;
mod store;

#[doc(inline)]
pub use shared::SharedStore;
#[doc(inline)]
pub use store::{Batch, BatchError, PersistError, Store};
