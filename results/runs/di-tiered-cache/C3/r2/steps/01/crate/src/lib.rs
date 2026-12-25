//! A two-tier key-value cache.
//!
//! [`TieredCache`] combines a fast primary store with a slower fallback
//! store. Both implement the [`Store`](store::Store) trait, which users can
//! implement for their own backends (disk, remote, ...).

mod cache;
pub mod store;

#[doc(inline)]
pub use cache::TieredCache;
