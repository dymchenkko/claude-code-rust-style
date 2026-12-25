//! A two-tier key-value cache.

pub mod store;
pub mod tiered;

pub use tiered::TieredCache;
