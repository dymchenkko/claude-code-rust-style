//! An embeddable key-value store.
//!
//! [`Store`] maps string keys to byte values, optionally expiring each value after a
//! time-to-live. Time comes from a [`clock::Clock`], so tests can drive expiry
//! deterministically with [`clock::ManualClock`]. Stores can be saved to and loaded from
//! files with [`Store::save`] and [`Store::load`]; failures are reported as
//! [`PersistError`]. Several changes can be applied atomically with a [`Batch`] and
//! [`Store::apply`].
//!
//! To use one store from many threads, wrap it in a [`SharedStore`], a cloneable handle
//! that also counts cache hits and misses.
//!
//! ```
//! use kvlite::Store;
//! use kvlite::clock::SystemClock;
//!
//! let mut store = Store::new(SystemClock);
//! store.set("greeting", b"hello");
//! assert_eq!(store.get("greeting"), Some(b"hello".to_vec()));
//! ```

mod batch;
pub mod clock;
mod error;
mod format;
mod shared;
mod store;

#[doc(inline)]
pub use batch::Batch;
#[doc(inline)]
pub use error::{BatchError, PersistError};
#[doc(inline)]
pub use shared::SharedStore;
#[doc(inline)]
pub use store::Store;
