//! The two-tier cache.

use crate::store::Store;

/// A cache combining a fast primary store with a slower fallback store.
///
/// - [`get`](Self::get) checks the primary first, then the fallback. A value
///   found only in the fallback is copied into the primary.
/// - [`put`](Self::put) writes to both stores.
/// - [`delete`](Self::delete) removes the key from both stores.
///
/// `TieredCache` itself implements [`Store`], so caches can be stacked or
/// passed anywhere a store is expected.
///
/// # Examples
///
/// ```
/// use tiered::TieredCache;
/// use tiered::store::MemoryStore;
///
/// let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
/// cache.put("k", b"v".to_vec());
/// assert_eq!(cache.get("k"), Some(b"v".to_vec()));
///
/// cache.delete("k");
/// assert_eq!(cache.get("k"), None);
/// ```
#[derive(Debug, Clone, Default)]
pub struct TieredCache<P, F> {
    primary: P,
    fallback: F,
}

impl<P: Store, F: Store> TieredCache<P, F> {
    /// Creates a cache from a `primary` and a `fallback` store.
    ///
    /// Existing contents of both stores are kept. Keys present only in the
    /// primary are still served by [`get`](Self::get).
    pub fn new(primary: P, fallback: F) -> Self {
        Self { primary, fallback }
    }

    /// Returns the value for `key`, checking the primary before the fallback.
    ///
    /// On a primary miss and fallback hit, the value is copied into the primary.
    pub fn get(&mut self, key: impl AsRef<str>) -> Option<Vec<u8>> {
        let key = key.as_ref();
        if let Some(value) = self.primary.get(key) {
            return Some(value);
        }
        let value = self.fallback.get(key)?;
        self.primary.put(key, value.clone());
        Some(value)
    }

    /// Stores `value` under `key` in both the primary and the fallback.
    pub fn put(&mut self, key: impl AsRef<str>, value: Vec<u8>) {
        let key = key.as_ref();
        self.primary.put(key, value.clone());
        self.fallback.put(key, value);
    }

    /// Removes `key` from both the primary and the fallback.
    pub fn delete(&mut self, key: impl AsRef<str>) {
        let key = key.as_ref();
        self.primary.delete(key);
        self.fallback.delete(key);
    }

    /// Returns a reference to the primary store.
    pub fn primary(&self) -> &P {
        &self.primary
    }

    /// Returns a reference to the fallback store.
    pub fn fallback(&self) -> &F {
        &self.fallback
    }

    /// Returns a mutable reference to the primary store.
    ///
    /// Changes made directly to a store bypass the cache's write-to-both rule.
    pub fn primary_mut(&mut self) -> &mut P {
        &mut self.primary
    }

    /// Returns a mutable reference to the fallback store.
    ///
    /// Changes made directly to a store bypass the cache's write-to-both rule.
    pub fn fallback_mut(&mut self) -> &mut F {
        &mut self.fallback
    }

    /// Consumes the cache, returning the `(primary, fallback)` stores.
    pub fn into_parts(self) -> (P, F) {
        (self.primary, self.fallback)
    }
}

impl<P: Store, F: Store> Store for TieredCache<P, F> {
    fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        Self::get(self, key)
    }

    fn put(&mut self, key: &str, value: Vec<u8>) {
        Self::put(self, key, value);
    }

    fn delete(&mut self, key: &str) {
        Self::delete(self, key);
    }
}
