//! An embeddable key-value store.
//!
//! [`Store`] maps string keys to byte values. Each value may optionally carry
//! a time-to-live (TTL), after which it is treated as absent. Time is read from
//! a [`Clock`](clock::Clock), so expiry can be tested deterministically with
//! [`ManualClock`](clock::ManualClock).
//!
//! Multiple changes can be grouped into a [`Batch`] and applied all-or-nothing
//! with [`Store::apply`].
//!
//! To use one store from many threads, wrap it in a [`SharedStore`], a cheaply
//! cloneable handle that also counts `get` hits and misses.
//!
//! A store can be saved to a file with [`Store::save`] and restored with
//! [`Store::load`]; failures are reported as [`PersistError`].
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
//! use kvlite::Store;
//! use kvlite::clock::ManualClock;
//!
//! let clock = ManualClock::new();
//! let mut store = Store::new(clock.clone());
//!
//! store.set("greeting", b"hello".to_vec());
//! store.set_with_ttl("session", b"abc".to_vec(), Duration::from_secs(30));
//! assert_eq!(store.len(), 2);
//!
//! clock.advance_millis(30_000);
//! assert_eq!(store.get("session"), None);
//! assert_eq!(store.get("greeting"), Some(b"hello".to_vec()));
//! ```

pub mod clock;
mod shared;
mod store;

#[doc(inline)]
pub use shared::SharedStore;
#[doc(inline)]
pub use store::{Batch, BatchError, PersistError, Store};
