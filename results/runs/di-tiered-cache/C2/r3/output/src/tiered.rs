//! The two-tier cache.

use crate::store::Store;

/// A cache that combines a fast primary store with a slower fallback store.
///
/// Reads check the primary first and fall back to the fallback store. A value
/// found only in the fallback is copied into the primary so later reads are
/// served by the fast tier. Writes and deletes are applied to both stores.
///
/// The two stores may be different types, for example a
/// [`MemoryStore`](crate::store::MemoryStore) in front of a disk-backed store.
///
/// # Examples
///
/// ```
/// use tiered::TieredCache;
/// use tiered::store::{MemoryStore, Store};
///
/// let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
/// cache.put("k", vec![1, 2, 3]);
/// assert_eq!(cache.get("k"), Some(vec![1, 2, 3]));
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
    /// Creates a cache from a primary and a fallback store, taking ownership
    /// of both.
    #[must_use]
    pub fn new(primary: P, fallback: F) -> Self {
        Self { primary, fallback }
    }

    /// Returns the value stored under `key`.
    ///
    /// The primary store is checked first. If the key is missing there but
    /// present in the fallback store, the value is copied into the primary
    /// before being returned. Returns `None` if neither store has the key.
    pub fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        if let Some(value) = self.primary.get(key) {
            return Some(value);
        }
        let value = self.fallback.get(key)?;
        self.primary.put(key, value.clone());
        Some(value)
    }

    /// Stores `value` under `key` in both the primary and the fallback store.
    pub fn put(&mut self, key: &str, value: Vec<u8>) {
        self.primary.put(key, value.clone());
        self.fallback.put(key, value);
    }

    /// Removes `key` from both the primary and the fallback store.
    pub fn delete(&mut self, key: &str) {
        self.primary.delete(key);
        self.fallback.delete(key);
    }
}

impl<P, F> TieredCache<P, F> {
    /// Returns a shared reference to the primary store.
    pub fn primary(&self) -> &P {
        &self.primary
    }

    /// Returns a mutable reference to the primary store.
    ///
    /// Changes made directly to the store bypass the cache and are not
    /// mirrored to the fallback store.
    pub fn primary_mut(&mut self) -> &mut P {
        &mut self.primary
    }

    /// Returns a shared reference to the fallback store.
    pub fn fallback(&self) -> &F {
        &self.fallback
    }

    /// Returns a mutable reference to the fallback store.
    ///
    /// Changes made directly to the store bypass the cache and are not
    /// mirrored to the primary store.
    pub fn fallback_mut(&mut self) -> &mut F {
        &mut self.fallback
    }

    /// Consumes the cache and returns the primary and fallback stores.
    #[must_use]
    pub fn into_inner(self) -> (P, F) {
        (self.primary, self.fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryStore;

    /// A store that counts calls, to check which tier served a request.
    #[derive(Debug, Default)]
    struct CountingStore {
        inner: MemoryStore,
        gets: usize,
        puts: usize,
        deletes: usize,
    }

    impl Store for CountingStore {
        fn get(&mut self, key: &str) -> Option<Vec<u8>> {
            self.gets += 1;
            self.inner.get(key)
        }

        fn put(&mut self, key: &str, value: Vec<u8>) {
            self.puts += 1;
            self.inner.put(key, value);
        }

        fn delete(&mut self, key: &str) {
            self.deletes += 1;
            self.inner.delete(key);
        }
    }

    #[test]
    fn get_missing_returns_none() {
        let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
        assert_eq!(cache.get("missing"), None);
        assert!(cache.primary().is_empty());
    }

    #[test]
    fn get_prefers_primary() {
        let mut primary = MemoryStore::new();
        primary.put("k", b"primary".to_vec());
        let mut fallback = CountingStore::default();
        fallback.inner.put("k", b"fallback".to_vec());

        let mut cache = TieredCache::new(primary, fallback);
        assert_eq!(cache.get("k"), Some(b"primary".to_vec()));
        assert_eq!(cache.fallback().gets, 0);
    }

    #[test]
    fn get_from_fallback_populates_primary() {
        let mut fallback = CountingStore::default();
        fallback.inner.put("k", b"v".to_vec());
        let mut cache = TieredCache::new(MemoryStore::new(), fallback);

        assert_eq!(cache.get("k"), Some(b"v".to_vec()));
        assert_eq!(cache.primary_mut().get("k"), Some(b"v".to_vec()));

        // A second read is served by the primary.
        assert_eq!(cache.get("k"), Some(b"v".to_vec()));
        assert_eq!(cache.fallback().gets, 1);
    }

    #[test]
    fn put_writes_both() {
        let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
        cache.put("k", b"v".to_vec());

        let (mut primary, mut fallback) = cache.into_inner();
        assert_eq!(primary.get("k"), Some(b"v".to_vec()));
        assert_eq!(fallback.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn put_overwrites_both() {
        let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
        cache.put("k", b"old".to_vec());
        cache.put("k", b"new".to_vec());

        assert_eq!(cache.get("k"), Some(b"new".to_vec()));
        assert_eq!(cache.fallback_mut().get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn delete_removes_from_both() {
        let mut cache = TieredCache::new(CountingStore::default(), CountingStore::default());
        cache.put("k", b"v".to_vec());
        cache.delete("k");

        assert_eq!(cache.get("k"), None);
        assert_eq!(cache.primary().deletes, 1);
        assert_eq!(cache.fallback().deletes, 1);
        assert!(cache.primary().inner.is_empty());
        assert!(cache.fallback().inner.is_empty());
    }

    #[test]
    fn delete_missing_is_noop() {
        let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
        cache.put("keep", b"v".to_vec());
        cache.delete("missing");
        assert_eq!(cache.get("keep"), Some(b"v".to_vec()));
    }

    #[test]
    fn stores_can_differ_in_type() {
        let mut cache = TieredCache::new(MemoryStore::new(), CountingStore::default());
        cache.put("k", vec![]);
        assert_eq!(cache.get("k"), Some(vec![]));
        assert_eq!(cache.fallback().puts, 1);
    }

}
