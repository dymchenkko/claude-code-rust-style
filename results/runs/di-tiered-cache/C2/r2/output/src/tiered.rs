//! The two-tier cache.

use crate::store::Store;

/// A cache that combines a fast primary store with a slower fallback store.
///
/// The two stores may be different types, for example a
/// [`MemoryStore`](crate::store::MemoryStore) in front of a disk-backed or
/// remote store. Both are owned by the cache; use [`primary`](Self::primary),
/// [`fallback`](Self::fallback), or [`into_parts`](Self::into_parts) to reach
/// them.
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
/// use tiered::{Store, TieredCache};
/// use tiered::store::MemoryStore;
///
/// let mut slow = MemoryStore::new();
/// slow.put("k", b"v".to_vec());
///
/// let mut cache = TieredCache::new(MemoryStore::new(), slow);
/// assert_eq!(cache.get("k"), Some(b"v".to_vec()));
/// // The value was promoted into the primary store.
/// assert_eq!(cache.primary_mut().get("k"), Some(b"v".to_vec()));
/// ```
#[derive(Debug, Clone, Default)]
pub struct TieredCache<P, F> {
    primary: P,
    fallback: F,
}

impl<P: Store, F: Store> TieredCache<P, F> {
    /// Creates a cache from a `primary` store and a `fallback` store, taking
    /// ownership of both.
    pub fn new(primary: P, fallback: F) -> Self {
        Self { primary, fallback }
    }

    /// Returns the value for `key`.
    ///
    /// The primary store is checked first. On a miss, the fallback store is
    /// checked, and a value found there is copied into the primary store
    /// before being returned.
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
    /// The fallback store is written first, then the primary.
    pub fn put(&mut self, key: impl AsRef<str>, value: Vec<u8>) {
        let key = key.as_ref();
        self.fallback.put(key, value.clone());
        self.primary.put(key, value);
    }

    /// Removes `key` from both stores.
    ///
    /// The primary store is cleared first, then the fallback.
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

    /// Returns a mutable reference to the primary store.
    ///
    /// Writing to it directly bypasses the cache and can leave the two stores
    /// out of sync.
    pub fn primary_mut(&mut self) -> &mut P {
        &mut self.primary
    }

    /// Returns a shared reference to the fallback store.
    pub fn fallback(&self) -> &F {
        &self.fallback
    }

    /// Returns a mutable reference to the fallback store.
    ///
    /// Writing to it directly bypasses the cache and can leave the two stores
    /// out of sync.
    pub fn fallback_mut(&mut self) -> &mut F {
        &mut self.fallback
    }

    /// Consumes the cache and returns the `(primary, fallback)` stores.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryStore;
    use std::collections::BTreeMap;

    /// A store of a different type than `MemoryStore` that counts reads, to
    /// observe whether the fallback is consulted.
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
            self.map.insert(key.to_owned(), value);
        }

        fn delete(&mut self, key: &str) {
            self.map.remove(key);
        }
    }

    fn cache() -> TieredCache<MemoryStore, CountingStore> {
        TieredCache::new(MemoryStore::new(), CountingStore::default())
    }

    #[test]
    fn get_missing_returns_none() {
        let mut c = cache();
        assert_eq!(c.get("nope"), None);
        assert!(c.primary().is_empty());
    }

    #[test]
    fn put_writes_both_stores() {
        let mut c = cache();
        c.put("k", b"v".to_vec());
        assert_eq!(c.primary_mut().get("k"), Some(b"v".to_vec()));
        assert_eq!(c.fallback().map.get("k"), Some(&b"v".to_vec()));
    }

    #[test]
    fn primary_hit_skips_fallback() {
        let mut c = cache();
        c.put("k", b"v".to_vec());
        assert_eq!(c.get("k"), Some(b"v".to_vec()));
        assert_eq!(c.fallback().gets, 0);
    }

    #[test]
    fn primary_value_wins_over_fallback() {
        let mut c = cache();
        c.primary_mut().put("k", b"fast".to_vec());
        c.fallback_mut().put("k", b"slow".to_vec());
        assert_eq!(c.get("k"), Some(b"fast".to_vec()));
    }

    #[test]
    fn fallback_hit_is_promoted() {
        let mut c = cache();
        c.fallback_mut().put("k", b"v".to_vec());

        assert_eq!(c.get("k"), Some(b"v".to_vec()));
        assert_eq!(c.fallback().gets, 1);
        assert_eq!(c.primary_mut().get("k"), Some(b"v".to_vec()));

        // Second read is served by the primary.
        assert_eq!(c.get("k"), Some(b"v".to_vec()));
        assert_eq!(c.fallback().gets, 1);
    }

    #[test]
    fn put_overwrites() {
        let mut c = cache();
        c.put("k", b"one".to_vec());
        c.put("k", b"two".to_vec());
        assert_eq!(c.get("k"), Some(b"two".to_vec()));
        assert_eq!(c.fallback().map.get("k"), Some(&b"two".to_vec()));
    }

    #[test]
    fn delete_removes_from_both_stores() {
        let mut c = cache();
        c.put("k", b"v".to_vec());
        c.delete("k");
        assert_eq!(c.get("k"), None);
        assert!(c.primary().is_empty());
        assert!(c.fallback().map.is_empty());
    }

    #[test]
    fn delete_missing_is_noop() {
        let mut c = cache();
        c.put("other", b"v".to_vec());
        c.delete("k");
        assert_eq!(c.get("other"), Some(b"v".to_vec()));
    }

    #[test]
    fn accepts_owned_string_keys() {
        let mut c = cache();
        let key = String::from("k");
        c.put(&key, b"v".to_vec());
        assert_eq!(c.get(key.clone()), Some(b"v".to_vec()));
        c.delete(key);
        assert_eq!(c.get("k"), None);
    }

    #[test]
    fn into_parts_returns_stores() {
        let mut c = cache();
        c.put("k", b"v".to_vec());
        let (primary, fallback) = c.into_parts();
        assert_eq!(primary.len(), 1);
        assert_eq!(fallback.map.len(), 1);
    }

    #[test]
    fn nests_as_a_store() {
        let inner = TieredCache::new(MemoryStore::new(), MemoryStore::new());
        let mut outer = TieredCache::new(MemoryStore::new(), inner);
        outer.fallback_mut().fallback_mut().put("k", b"deep".to_vec());

        assert_eq!(outer.get("k"), Some(b"deep".to_vec()));
        assert_eq!(outer.primary().len(), 1);
        assert_eq!(outer.fallback().primary().len(), 1);
    }
}
