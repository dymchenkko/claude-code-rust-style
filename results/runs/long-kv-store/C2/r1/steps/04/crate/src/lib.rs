//! An embeddable key-value store.
//!
//! [`Store`] maps string keys to byte values, optionally with a time-to-live.
//! Time comes from a [`Clock`](clock::Clock), so expiry can be tested
//! deterministically with [`ManualClock`](clock::ManualClock). A store can be
//! written to disk with [`Store::save`] and read back with [`Store::load`].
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
//!
//! # File format (version 1)
//!
//! [`Store::save`] writes, and [`Store::load`] reads, the following layout.
//!
//! All integers are little-endian.
//!
//! ```text
//! header (22 bytes)
//!   magic         4 bytes   b"KVLT"
//!   version       u16       1
//!   payload_len   u64       number of payload bytes that follow the header
//!   payload_crc   u32       CRC-32 (IEEE) of the payload
//!   header_crc    u32       CRC-32 (IEEE) of the 18 header bytes before it
//! payload
//!   count         u64       number of entries
//!   count × entry
//!     key_len     u64
//!     key         key_len bytes, UTF-8
//!     value_len   u64
//!     value       value_len bytes, arbitrary
//!     has_ttl     u8        0 = never expires, 1 = expires
//!     ttl_millis  u64       remaining time-to-live; present only if has_ttl == 1
//! ```
//!
//! Lengths prefix every key and value, so keys may contain any character and
//! values any byte. The magic and version occupy the same offsets in every
//! version, so a future reader can always tell which version it was given.
//!
//! Because the header records the payload length and both parts are
//! checksummed, a file that ends early is reported as truncated while one
//! whose bytes were altered is reported as corrupt.

mod batch;
pub mod clock;
mod persist;
mod shared;
mod store;

pub use batch::{ApplyError, Batch};
pub use persist::{LoadError, SaveError};
pub use shared::SharedStore;
pub use store::Store;
