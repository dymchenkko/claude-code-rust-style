//! An embeddable key-value store.
//!
//! [`Store`] maps string keys to byte values, optionally with a time-to-live.
//! Time is read from a [`Clock`](clock::Clock), so expiry can be tested
//! deterministically with [`ManualClock`](clock::ManualClock). Stores can be
//! persisted with [`Store::save`] and [`Store::load`], and several changes can
//! be applied all-or-nothing with a [`Batch`]. To use one store from many
//! threads, wrap it in a [`SharedStore`].
//!
//! ```
//! use std::time::Duration;
//! use kvlite::Store;
//! use kvlite::clock::ManualClock;
//!
//! let clock = ManualClock::new();
//! let mut store = Store::new(clock.clone());
//!
//! store.set_with_ttl("session", b"token".to_vec(), Duration::from_secs(1));
//! assert_eq!(store.get("session"), Some(b"token".to_vec()));
//!
//! clock.advance_millis(1_000);
//! assert_eq!(store.get("session"), None);
//! ```

// `clock` is provided and must not be modified; exempt it from pedantic lints.
#[expect(
    clippy::cast_possible_truncation,
    clippy::must_use_candidate,
    reason = "provided module, not ours to change"
)]
pub mod clock;
mod shared;
mod store;

pub use shared::SharedStore;

pub use store::{ApplyError, Batch, LoadError, SaveError, Store};
