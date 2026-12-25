//! An embeddable key-value store.
//!
//! [`Store`] maps string keys to byte values, optionally expiring each value after a
//! time-to-live. Time comes from a [`clock::Clock`], so tests can drive expiry
//! deterministically with [`clock::ManualClock`].
//!
//! ```
//! use kvlite::Store;
//! use kvlite::clock::SystemClock;
//!
//! let mut store = Store::new(SystemClock);
//! store.set("greeting", b"hello");
//! assert_eq!(store.get("greeting"), Some(b"hello".to_vec()));
//! ```

pub mod clock;
mod store;

#[doc(inline)]
pub use store::Store;
