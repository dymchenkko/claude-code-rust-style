//! A cache that layers a fast primary store over a slower fallback store.

use crate::store::Store;

/// A two-tier cache: reads check `primary` first, then `fallback`.
///
/// The two stores may be different types, e.g. a [`MemoryStore`] in front of
/// a disk-backed store. Writes and deletes go to both tiers. A value found
/// only in the fallback is copied into the primary on read.
///
/// [`MemoryStore`]: crate::store::MemoryStore
#[derive(Debug, Clone, Default)]
pub struct TieredCache<P, F> {
    primary: P,
    fallback: F,
}

impl<P: Store, F: Store> TieredCache<P, F> {
    /// Creates a cache that takes ownership of `primary` and `fallback`.
    pub fn new(primary: P, fallback: F) -> Self {
        Self { primary, fallback }
    }

    /// Returns the value for `key`, checking the primary store first.
    ///
    /// On a primary miss, the fallback is consulted; if it has the value, the
    /// value is copied into the primary before being returned.
    pub fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        if let Some(value) = self.primary.get(key) {
            return Some(value);
        }
        let value = self.fallback.get(key)?;
        self.primary.put(key, value.clone());
        Some(value)
    }

    /// Stores `value` under `key` in both stores.
    pub fn put(&mut self, key: &str, value: Vec<u8>) {
        // Write the fallback first so the primary never holds a value that
        // the fallback is missing.
        self.fallback.put(key, value.clone());
        self.primary.put(key, value);
    }

    /// Removes `key` from both stores.
    pub fn delete(&mut self, key: &str) {
        // Delete from the primary first so a stale value is never served from
        // it after the fallback no longer has the key.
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

    /// Consumes the cache and returns `(primary, fallback)`.
    pub fn into_parts(self) -> (P, F) {
        (self.primary, self.fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryStore;

    /// A store that wraps a `MemoryStore` and counts `get` calls, so tests can
    /// tell which tiers were consulted. It is a distinct type from
    /// `MemoryStore`, which also exercises mixed-type tiers.
    #[derive(Debug, Default)]
    struct CountingStore {
        inner: MemoryStore,
        gets: usize,
    }

    impl Store for CountingStore {
        fn get(&mut self, key: &str) -> Option<Vec<u8>> {
            self.gets += 1;
            self.inner.get(key)
        }

        fn put(&mut self, key: &str, value: Vec<u8>) {
            self.inner.put(key, value);
        }

        fn delete(&mut self, key: &str) {
            self.inner.delete(key);
        }
    }

    fn store_with(key: &str, value: &[u8]) -> MemoryStore {
        let mut store = MemoryStore::new();
        store.put(key, value.to_vec());
        store
    }

    #[test]
    fn get_missing_key_returns_none() {
        let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());

        assert_eq!(cache.get("absent"), None);
        assert!(cache.primary().is_empty());
    }

    #[test]
    fn get_primary_hit_skips_fallback() {
        let mut cache = TieredCache::new(store_with("k", b"primary"), CountingStore::default());

        assert_eq!(cache.get("k"), Some(b"primary".to_vec()));
        assert_eq!(cache.fallback().gets, 0);
    }

    #[test]
    fn get_prefers_primary_when_both_have_key() {
        let mut cache = TieredCache::new(store_with("k", b"new"), store_with("k", b"old"));

        assert_eq!(cache.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn get_fallback_hit_promotes_into_primary() {
        let mut cache = TieredCache::new(MemoryStore::new(), store_with("k", b"v"));

        assert_eq!(cache.get("k"), Some(b"v".to_vec()));

        let (mut primary, mut fallback) = cache.into_parts();
        assert_eq!(primary.get("k"), Some(b"v".to_vec()));
        assert_eq!(fallback.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn get_after_promotion_does_not_hit_fallback() {
        let mut fallback = CountingStore::default();
        fallback.put("k", b"v".to_vec());
        let mut cache = TieredCache::new(MemoryStore::new(), fallback);

        assert_eq!(cache.get("k"), Some(b"v".to_vec()));
        assert_eq!(cache.get("k"), Some(b"v".to_vec()));
        assert_eq!(cache.fallback().gets, 1);
    }

    #[test]
    fn put_writes_to_both_stores() {
        let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());

        cache.put("k", b"v".to_vec());

        let (mut primary, mut fallback) = cache.into_parts();
        assert_eq!(primary.get("k"), Some(b"v".to_vec()));
        assert_eq!(fallback.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn put_overwrites_existing_value() {
        let mut cache = TieredCache::new(store_with("k", b"old"), store_with("k", b"old"));

        cache.put("k", b"new".to_vec());

        assert_eq!(cache.get("k"), Some(b"new".to_vec()));
        let (_, mut fallback) = cache.into_parts();
        assert_eq!(fallback.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn delete_removes_from_both_stores() {
        let mut cache = TieredCache::new(store_with("k", b"v"), store_with("k", b"v"));

        cache.delete("k");

        assert_eq!(cache.get("k"), None);
        assert!(cache.primary().is_empty());
        assert!(cache.fallback().is_empty());
    }

    #[test]
    fn delete_missing_key_is_noop() {
        let mut cache = TieredCache::new(store_with("other", b"v"), MemoryStore::new());

        cache.delete("absent");

        assert_eq!(cache.primary().len(), 1);
    }
}
