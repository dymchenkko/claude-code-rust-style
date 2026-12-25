//! A two-tier key-value cache.
//!
//! [`TieredCache`] puts a fast primary [`Store`] in front of a slower fallback
//! [`Store`]. Reads check the primary first and promote fallback hits into the
//! primary; writes and deletes go to both tiers.
//!
//! ```
//! use tiered::{MemoryStore, TieredCache};
//!
//! let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
//! cache.put("greeting", b"hello".to_vec());
//! assert_eq!(cache.get("greeting"), Some(b"hello".to_vec()));
//! ```

pub mod store;
mod forward;
mod tiered;

pub use store::{MemoryStore, Store};
pub use tiered::TieredCache;
