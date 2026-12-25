//! A two-tier key-value cache.

pub mod store;
pub mod tiered_cache;

pub use tiered_cache::TieredCache;
