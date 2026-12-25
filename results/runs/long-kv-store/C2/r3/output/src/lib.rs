//! An embeddable key-value store.
//!
//! [`Store`] maps string keys to byte values, optionally with a time-to-live.
//! Time is read from a [`Clock`](clock::Clock), so expiry can be tested
//! deterministically with [`ManualClock`](clock::ManualClock). A store can be
//! written to a file with [`Store::save`] and read back with [`Store::load`].
//! Several changes can be applied atomically with a [`Batch`], and a
//! [`SharedStore`] lets many threads use one store at once.
//!
//! ```
//! use std::time::Duration;
//! use kvlite::Store;
//! use kvlite::clock::ManualClock;
//!
//! let clock = ManualClock::new();
//! let mut store = Store::new(clock.clone());
//! store.set_with_ttl("session", b"abc".to_vec(), Duration::from_secs(1));
//! assert_eq!(store.get("session"), Some(b"abc".to_vec()));
//!
//! clock.advance_millis(1_000);
//! assert_eq!(store.get("session"), None);
//! ```

mod batch;
pub mod clock;
mod persist;
mod shared;
mod store;

pub use batch::{ApplyError, Batch};
pub use persist::{LoadError, SaveError};
pub use shared::SharedStore;
pub use store::Store;
