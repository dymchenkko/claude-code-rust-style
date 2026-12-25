//! An embeddable key-value store.
//!
//! The main entry point is [`Store`], an in-memory map from string keys to
//! byte values with optional per-key expiry. Time is supplied through the
//! [`clock::Clock`] trait so expiry can be tested deterministically. Stores can be saved to and
//! loaded from snapshot files; failures are reported as [`PersistError`].

pub mod clock;
mod store;

#[doc(inline)]
pub use store::{PersistError, Store};
