//! The two-tier cache combining a primary and a fallback store.

use crate::store::Store;

/// A cache that puts a fast primary store in front of a slower fallback store.
///
/// Reads check the primary first and fall back to the fallback store. Values
/// found only in the fallback are copied into the primary, so later reads of
/// the same key are served from the primary. Writes and deletes go to both
/// stores.
///
/// The two stores may be different types, for example a [`MemoryStore`]
/// in front of a disk or remote store. Any type implementing [`Store`] works.
///
/// [`MemoryStore`]: crate::store::MemoryStore
///
/// # Examples
///
/// ```
/// use tiered::TieredCache;
/// use tiered::store::{MemoryStore, Store};
///
/// let mut slow = MemoryStore::new();
/// slow.put("greeting", b"hello".to_vec());
///
/// let mut cache = TieredCache::new(MemoryStore::new(), slow);
///
/// // Found in the fallback and promoted into the primary.
/// assert_eq!(cache.get("greeting"), Some(b"hello".to_vec()));
/// assert_eq!(cache.primary().len(), 1);
///
/// cache.put("name", b"ferris".to_vec());
/// assert_eq!(cache.fallback().len(), 2);
///
/// cache.delete("greeting");
/// assert_eq!(cache.get("greeting"), None);
/// ```
#[derive(Debug, Clone)]
pub struct TieredCache<P, F> {
    primary: P,
    fallback: F,
}

impl<P: Store, F: Store> TieredCache<P, F> {
    /// Creates a cache from a fast `primary` store and a slower `fallback` store.
    ///
    /// Existing contents of both stores are kept; the cache does not
    /// synchronize them up front.
    pub fn new(primary: P, fallback: F) -> Self {
        Self { primary, fallback }
    }

    /// Returns the value for `key`, checking the primary before the fallback.
    ///
    /// A value found only in the fallback is copied into the primary before
    /// it is returned. Returns `None` if neither store holds `key`.
    pub fn get(&mut self, key: impl AsRef<str>) -> Option<Vec<u8>> {
        let key = key.as_ref();
        if let Some(value) = self.primary.get(key) {
            return Some(value);
        }
        let value = self.fallback.get(key)?;
        self.primary.put(key, value.clone());
        Some(value)
    }

    /// Stores `value` under `key` in both stores.
    ///
    /// The fallback is written first, so the primary never holds a value the
    /// fallback has not received.
    pub fn put(&mut self, key: impl AsRef<str>, value: Vec<u8>) {
        let key = key.as_ref();
        self.fallback.put(key, value.clone());
        self.primary.put(key, value);
    }

    /// Removes `key` from both stores.
    ///
    /// The primary is cleared first, so a stale value is never left in the
    /// primary once the fallback no longer holds it.
    pub fn delete(&mut self, key: impl AsRef<str>) {
        let key = key.as_ref();
        self.primary.delete(key);
        self.fallback.delete(key);
    }
}

impl<P, F> TieredCache<P, F> {
    /// Returns a reference to the primary store.
    pub fn primary(&self) -> &P {
        &self.primary
    }

    /// Returns a reference to the fallback store.
    pub fn fallback(&self) -> &F {
        &self.fallback
    }

    /// Consumes the cache and returns the `(primary, fallback)` stores.
    pub fn into_parts(self) -> (P, F) {
        (self.primary, self.fallback)
    }
}
