//! A two-tier key-value cache.
//!
//! [`TieredCache`] puts a fast primary [`Store`](store::Store) in front of a
//! slower fallback store. Reads try the primary first and fill it from the
//! fallback on a miss; writes and deletes go to both stores, so the fallback
//! always holds the full data set and the primary can be dropped or cleared
//! at any time without losing data.
//!
//! Any type implementing [`store::Store`] can be used as either tier, and the
//! two tiers may be different types.
//!
//! # Examples
//!
//! ```
//! use tiered::TieredCache;
//! use tiered::store::{MemoryStore, Store};
//!
//! let mut disk = MemoryStore::new(); // stand-in for a slower store
//! disk.put("greeting", b"hello".to_vec());
//!
//! let mut cache = TieredCache::new(MemoryStore::new(), disk);
//! assert_eq!(cache.get("greeting"), Some(b"hello".to_vec()));
//!
//! // The value was copied into the primary on the way out.
//! assert_eq!(cache.primary().len(), 1);
//! ```

mod cache;
pub mod store;

#[doc(inline)]
pub use cache::TieredCache;
