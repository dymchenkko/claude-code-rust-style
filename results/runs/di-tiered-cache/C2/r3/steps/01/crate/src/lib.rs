//! A two-tier key-value cache.
//!
//! [`TieredCache`] puts a fast primary [`Store`] in front of a slower
//! fallback [`Store`]. Reads try the primary first and copy fallback hits
//! into it; writes and deletes go to both.
//!
//! ```
//! use tiered::TieredCache;
//! use tiered::store::{MemoryStore, Store};
//!
//! let mut fallback = MemoryStore::new();
//! fallback.put("greeting", b"hello".to_vec());
//!
//! let mut cache = TieredCache::new(MemoryStore::new(), fallback);
//! assert_eq!(cache.get("greeting"), Some(b"hello".to_vec()));
//! // The value has been copied into the primary store.
//! assert_eq!(cache.primary().len(), 1);
//! ```

pub mod store;
mod tiered;

pub use store::Store;
pub use tiered::TieredCache;
