//! A cache that layers a fast primary store over a slower fallback store.

use crate::store::Store;

/// A two-tier cache combining a fast `primary` store with a slower
/// `fallback` store.
///
/// Reads check the primary first and fall back to the fallback store; a value
/// found only in the fallback is copied into the primary. Writes and deletes
/// go to both stores.
///
/// The two stores may be different types, for example a
/// [`MemoryStore`](crate::store::MemoryStore) in front of a disk store.
///
/// # Examples
///
/// ```
/// use tiered::store::{MemoryStore, Store};
/// use tiered::tiered::TieredCache;
///
/// let mut fallback = MemoryStore::new();
/// fallback.put("k", b"v".to_vec());
///
/// let mut cache = TieredCache::new(MemoryStore::new(), fallback);
/// assert_eq!(cache.get("k"), Some(b"v".to_vec()));
/// // The value has been promoted into the primary store.
/// assert_eq!(cache.primary_mut().get("k"), Some(b"v".to_vec()));
/// ```
#[derive(Debug, Clone, Default)]
pub struct TieredCache<P, F> {
    primary: P,
    fallback: F,
}

impl<P: Store, F: Store> TieredCache<P, F> {
    /// Creates a cache that owns `primary` and `fallback`.
    pub fn new(primary: P, fallback: F) -> Self {
        Self { primary, fallback }
    }

    /// Returns the value for `key`, checking the primary store first.
    ///
    /// If the value is found only in the fallback store, it is copied into
    /// the primary store before being returned.
    pub fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        if let Some(value) = self.primary.get(key) {
            return Some(value);
        }
        let value = self.fallback.get(key)?;
        self.primary.put(key, value.clone());
        Some(value)
    }

    /// Stores `value` under `key` in both stores.
    ///
    /// The fallback store is written first so that the primary never holds a
    /// value the fallback has not seen.
    pub fn put(&mut self, key: &str, value: Vec<u8>) {
        self.fallback.put(key, value.clone());
        self.primary.put(key, value);
    }

    /// Removes `key` from both stores.
    pub fn delete(&mut self, key: &str) {
        self.primary.delete(key);
        self.fallback.delete(key);
    }

    /// Returns a reference to the primary store.
    pub fn primary(&self) -> &P {
        &self.primary
    }

    /// Returns a mutable reference to the primary store.
    pub fn primary_mut(&mut self) -> &mut P {
        &mut self.primary
    }

    /// Returns a reference to the fallback store.
    pub fn fallback(&self) -> &F {
        &self.fallback
    }

    /// Returns a mutable reference to the fallback store.
    pub fn fallback_mut(&mut self) -> &mut F {
        &mut self.fallback
    }

    /// Consumes the cache, returning the `(primary, fallback)` stores.
    pub fn into_parts(self) -> (P, F) {
        (self.primary, self.fallback)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::store::MemoryStore;

    /// A store of a different type than `MemoryStore` that counts reads, used
    /// to check that mixed store types work and that the fallback is skipped
    /// on primary hits.
    #[derive(Debug, Default)]
    struct CountingStore {
        map: BTreeMap<String, Vec<u8>>,
        gets: usize,
    }

    impl Store for CountingStore {
        fn get(&mut self, key: &str) -> Option<Vec<u8>> {
            self.gets += 1;
            self.map.get(key).cloned()
        }

        fn put(&mut self, key: &str, value: Vec<u8>) {
            self.map.insert(key.to_string(), value);
        }

        fn delete(&mut self, key: &str) {
            self.map.remove(key);
        }
    }

    fn new_cache() -> TieredCache<MemoryStore, CountingStore> {
        TieredCache::new(MemoryStore::new(), CountingStore::default())
    }

    #[test]
    fn get_missing_key_returns_none() {
        let mut cache = new_cache();

        assert_eq!(cache.get("missing"), None);
        assert!(cache.primary().is_empty());
    }

    #[test]
    fn get_primary_hit_skips_fallback() {
        let mut cache = new_cache();
        cache.primary_mut().put("k", b"primary".to_vec());

        assert_eq!(cache.get("k"), Some(b"primary".to_vec()));
        assert_eq!(cache.fallback().gets, 0);
    }

    #[test]
    fn get_prefers_primary_over_fallback() {
        let mut cache = new_cache();
        cache.primary_mut().put("k", b"primary".to_vec());
        cache.fallback_mut().put("k", b"fallback".to_vec());

        assert_eq!(cache.get("k"), Some(b"primary".to_vec()));
    }

    #[test]
    fn get_fallback_hit_promotes_to_primary() {
        let mut cache = new_cache();
        cache.fallback_mut().put("k", b"v".to_vec());

        assert_eq!(cache.get("k"), Some(b"v".to_vec()));
        assert_eq!(cache.primary_mut().get("k"), Some(b"v".to_vec()));

        // A second read is served by the primary.
        assert_eq!(cache.get("k"), Some(b"v".to_vec()));
        assert_eq!(cache.fallback().gets, 1);
    }

    #[test]
    fn put_writes_both_stores() {
        let mut cache = new_cache();

        cache.put("k", b"v".to_vec());

        assert_eq!(cache.primary_mut().get("k"), Some(b"v".to_vec()));
        assert_eq!(cache.fallback_mut().get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn put_overwrites_existing_value() {
        let mut cache = new_cache();
        cache.put("k", b"old".to_vec());

        cache.put("k", b"new".to_vec());

        assert_eq!(cache.get("k"), Some(b"new".to_vec()));
        assert_eq!(cache.fallback_mut().get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn delete_removes_from_both_stores() {
        let mut cache = new_cache();
        cache.put("k", b"v".to_vec());

        cache.delete("k");

        assert_eq!(cache.get("k"), None);
        assert!(cache.primary().is_empty());
        assert!(cache.fallback().map.is_empty());
    }

    #[test]
    fn delete_removes_fallback_only_key() {
        let mut cache = new_cache();
        cache.fallback_mut().put("k", b"v".to_vec());

        cache.delete("k");

        assert_eq!(cache.get("k"), None);
    }

    #[test]
    fn delete_missing_key_is_noop() {
        let mut cache = new_cache();
        cache.put("other", b"v".to_vec());

        cache.delete("missing");

        assert_eq!(cache.get("other"), Some(b"v".to_vec()));
    }

    #[test]
    fn empty_value_round_trips() {
        let mut cache = new_cache();
        cache.fallback_mut().put("k", Vec::new());

        assert_eq!(cache.get("k"), Some(Vec::new()));
        assert_eq!(cache.primary_mut().get("k"), Some(Vec::new()));
    }

    #[test]
    fn into_parts_returns_stores() {
        let mut cache = new_cache();
        cache.put("k", b"v".to_vec());

        let (mut primary, mut fallback) = cache.into_parts();

        assert_eq!(primary.get("k"), Some(b"v".to_vec()));
        assert_eq!(fallback.get("k"), Some(b"v".to_vec()));
    }
}
