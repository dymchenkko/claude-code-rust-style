//! The two-tier cache.

use crate::store::Store;

/// A cache that combines a fast primary store with a slower fallback store.
///
/// The two stores are owned by the cache and may be of different types, for
/// example a [`MemoryStore`](crate::MemoryStore) in front of a disk or remote
/// store.
///
/// - [`get`](Self::get) checks the primary first, then the fallback. A value
///   found only in the fallback is copied into the primary.
/// - [`put`](Self::put) writes to both stores.
/// - [`delete`](Self::delete) removes the key from both stores.
///
/// `TieredCache` itself implements [`Store`], so caches can be nested.
///
/// # Examples
///
/// ```
/// use tiered::{MemoryStore, Store, TieredCache};
///
/// let mut slow = MemoryStore::new();
/// slow.put("k", b"v".to_vec());
///
/// let mut cache = TieredCache::new(MemoryStore::new(), slow);
/// assert_eq!(cache.get("k"), Some(b"v".to_vec()));
///
/// // The fallback hit was promoted into the primary.
/// assert_eq!(cache.primary().len(), 1);
/// ```
#[derive(Debug, Clone, Default)]
pub struct TieredCache<P, F> {
    primary: P,
    fallback: F,
}

impl<P: Store, F: Store> TieredCache<P, F> {
    /// Creates a cache from a fast `primary` store and a slower `fallback` store.
    ///
    /// Existing contents of either store are left untouched and remain visible
    /// through the cache.
    pub fn new(primary: P, fallback: F) -> Self {
        Self { primary, fallback }
    }

    /// Returns the value for `key`, checking the primary store first.
    ///
    /// On a primary miss the fallback is consulted; if it holds the key, the
    /// value is copied into the primary before being returned.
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
    /// The fallback is written first so the slower, typically more durable tier
    /// is updated before the primary.
    pub fn put(&mut self, key: impl AsRef<str>, value: Vec<u8>) {
        let key = key.as_ref();
        self.fallback.put(key, value.clone());
        self.primary.put(key, value);
    }

    /// Removes `key` from both stores.
    pub fn delete(&mut self, key: impl AsRef<str>) {
        let key = key.as_ref();
        self.primary.delete(key);
        self.fallback.delete(key);
    }
}

impl<P, F> TieredCache<P, F> {
    /// Returns a shared reference to the primary store.
    pub fn primary(&self) -> &P {
        &self.primary
    }

    /// Returns a shared reference to the fallback store.
    pub fn fallback(&self) -> &F {
        &self.fallback
    }

    /// Returns a mutable reference to the primary store.
    ///
    /// Changes made directly to a store bypass the cache and can make the two
    /// tiers disagree.
    pub fn primary_mut(&mut self) -> &mut P {
        &mut self.primary
    }

    /// Returns a mutable reference to the fallback store.
    ///
    /// Changes made directly to a store bypass the cache and can make the two
    /// tiers disagree.
    pub fn fallback_mut(&mut self) -> &mut F {
        &mut self.fallback
    }

    /// Consumes the cache and returns the `(primary, fallback)` stores.
    pub fn into_inner(self) -> (P, F) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryStore;

    /// A store wrapper that counts calls, to verify which tier is touched.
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

    fn memory_with(key: &str, value: &[u8]) -> MemoryStore {
        let mut store = MemoryStore::new();
        store.put(key, value.to_vec());
        store
    }

    #[test]
    fn get_missing_returns_none() {
        let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
        assert_eq!(cache.get("nope"), None);
        assert!(cache.primary().is_empty());
    }

    #[test]
    fn get_primary_hit_skips_fallback() {
        let fallback = CountingStore::default();
        let mut cache = TieredCache::new(memory_with("k", b"v"), fallback);
        assert_eq!(cache.get("k"), Some(b"v".to_vec()));
        assert_eq!(cache.fallback().gets, 0);
    }

    #[test]
    fn get_fallback_hit_promotes_to_primary() {
        let mut cache = TieredCache::new(CountingStore::default(), memory_with("k", b"v"));
        assert_eq!(cache.get("k"), Some(b"v".to_vec()));
        assert_eq!(cache.primary().puts, 1);
        assert_eq!(cache.primary_mut().inner.get("k"), Some(b"v".to_vec()));

        // A second read is served by the primary without another promotion.
        assert_eq!(cache.get("k"), Some(b"v".to_vec()));
        assert_eq!(cache.primary().puts, 1);
    }

    #[test]
    fn get_prefers_primary_when_tiers_disagree() {
        let mut cache = TieredCache::new(memory_with("k", b"fast"), memory_with("k", b"slow"));
        assert_eq!(cache.get("k"), Some(b"fast".to_vec()));
    }

    #[test]
    fn put_writes_both_tiers() {
        let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
        cache.put("k", b"v".to_vec());
        let (mut primary, mut fallback) = cache.into_inner();
        assert_eq!(primary.get("k"), Some(b"v".to_vec()));
        assert_eq!(fallback.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn put_overwrites_existing_value() {
        let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
        cache.put("k", b"old".to_vec());
        cache.put("k", b"new".to_vec());
        assert_eq!(cache.get("k"), Some(b"new".to_vec()));
        assert_eq!(cache.fallback_mut().get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn delete_removes_from_both_tiers() {
        let mut cache = TieredCache::new(memory_with("k", b"v"), memory_with("k", b"v"));
        cache.delete("k");
        assert_eq!(cache.get("k"), None);
        assert!(cache.primary().is_empty());
        assert!(cache.fallback().is_empty());
    }

    #[test]
    fn delete_missing_key_is_noop() {
        let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
        cache.delete("nope");
        assert_eq!(cache.get("nope"), None);
    }

    #[test]
    fn accepts_owned_string_keys() {
        let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
        let key = String::from("k");
        cache.put(&key, b"v".to_vec());
        assert_eq!(cache.get(key.clone()), Some(b"v".to_vec()));
        cache.delete(key);
        assert!(cache.primary().is_empty());
    }

    #[test]
    fn nests_as_a_store() {
        let inner = TieredCache::new(MemoryStore::new(), memory_with("k", b"v"));
        let mut outer = TieredCache::new(MemoryStore::new(), inner);
        assert_eq!(outer.get("k"), Some(b"v".to_vec()));
        assert_eq!(outer.primary().len(), 1);
        assert_eq!(outer.fallback().primary().len(), 1);
    }

    #[test]
    fn works_through_dyn_store() {
        let mut cache: TieredCache<Box<dyn Store>, Box<dyn Store>> = TieredCache::new(
            Box::new(MemoryStore::new()),
            Box::new(memory_with("k", b"v")),
        );
        assert_eq!(cache.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn works_with_borrowed_stores() {
        let mut primary = MemoryStore::new();
        let mut fallback = memory_with("k", b"v");
        {
            let mut cache = TieredCache::new(&mut primary, &mut fallback);
            assert_eq!(cache.get("k"), Some(b"v".to_vec()));
        }
        assert_eq!(primary.len(), 1);
    }
}
