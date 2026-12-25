//! A cache that layers a fast primary store over a slower fallback store.

use crate::store::Store;

/// Combines a fast `primary` store with a slower `fallback` store.
///
/// Reads check the primary first and fall back to the fallback store,
/// copying any value found there into the primary. Writes and deletes go to
/// both stores.
///
/// The two stores may be different types, e.g. a
/// [`MemoryStore`](crate::store::MemoryStore) in front of a disk store.
/// `TieredCache` itself implements [`Store`], so tiers can be nested.
#[derive(Debug, Clone, Default)]
pub struct TieredCache<P, F> {
    primary: P,
    fallback: F,
}

impl<P: Store, F: Store> TieredCache<P, F> {
    /// Creates a cache from a primary and a fallback store, taking ownership
    /// of both.
    pub fn new(primary: P, fallback: F) -> Self {
        Self { primary, fallback }
    }

    /// Returns the value for `key`, checking the primary store first and then
    /// the fallback. A value found only in the fallback is copied into the
    /// primary.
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
        self.fallback.put(key, value.clone());
        self.primary.put(key, value);
    }

    /// Removes `key` from both stores.
    pub fn delete(&mut self, key: &str) {
        self.primary.delete(key);
        self.fallback.delete(key);
    }
}

impl<P, F> TieredCache<P, F> {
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

    /// Consumes the cache, returning `(primary, fallback)`.
    pub fn into_parts(self) -> (P, F) {
        (self.primary, self.fallback)
    }
}

impl<P: Store, F: Store> Store for TieredCache<P, F> {
    fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        TieredCache::get(self, key)
    }

    fn put(&mut self, key: &str, value: Vec<u8>) {
        TieredCache::put(self, key, value)
    }

    fn delete(&mut self, key: &str) {
        TieredCache::delete(self, key)
    }
}

// Forwarding impls so a `TieredCache` can hold boxed trait objects
// (`Box<dyn Store>`) or borrow stores the caller keeps (`&mut S`).

impl<S: Store + ?Sized> Store for Box<S> {
    fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        (**self).get(key)
    }

    fn put(&mut self, key: &str, value: Vec<u8>) {
        (**self).put(key, value)
    }

    fn delete(&mut self, key: &str) {
        (**self).delete(key)
    }
}

impl<S: Store + ?Sized> Store for &mut S {
    fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        (**self).get(key)
    }

    fn put(&mut self, key: &str, value: Vec<u8>) {
        (**self).put(key, value)
    }

    fn delete(&mut self, key: &str) {
        (**self).delete(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryStore;
    use std::collections::BTreeMap;

    /// A store of a different type than `MemoryStore` that records how often
    /// it is read, standing in for a slow user-provided store.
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
    fn get_prefers_primary_and_skips_fallback() {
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
    fn fallback_hit_is_copied_into_primary() {
        let mut c = cache();
        c.fallback_mut().put("k", b"v".to_vec());
        assert!(c.primary().is_empty());

        assert_eq!(c.get("k"), Some(b"v".to_vec()));
        assert_eq!(c.fallback().gets, 1);
        assert_eq!(c.primary_mut().get("k"), Some(b"v".to_vec()));

        // Second read is served by the primary.
        assert_eq!(c.get("k"), Some(b"v".to_vec()));
        assert_eq!(c.fallback().gets, 1);
    }

    #[test]
    fn put_overwrites_in_both_stores() {
        let mut c = cache();
        c.put("k", b"one".to_vec());
        c.put("k", b"two".to_vec());
        assert_eq!(c.get("k"), Some(b"two".to_vec()));
        assert_eq!(c.fallback_mut().get("k"), Some(b"two".to_vec()));
    }

    #[test]
    fn delete_removes_from_both_stores() {
        let mut c = cache();
        c.put("k", b"v".to_vec());
        c.put("other", b"x".to_vec());
        c.delete("k");
        assert_eq!(c.get("k"), None);
        assert_eq!(c.primary_mut().get("k"), None);
        assert_eq!(c.fallback_mut().get("k"), None);
        assert_eq!(c.get("other"), Some(b"x".to_vec()));
    }

    #[test]
    fn delete_missing_key_is_noop() {
        let mut c = cache();
        c.delete("nope");
        assert_eq!(c.get("nope"), None);
    }

    #[test]
    fn empty_key_and_value() {
        let mut c = cache();
        c.put("", Vec::new());
        assert_eq!(c.get(""), Some(Vec::new()));
    }

    #[test]
    fn works_with_boxed_trait_objects() {
        let mut c: TieredCache<Box<dyn Store>, Box<dyn Store>> = TieredCache::new(
            Box::new(MemoryStore::new()),
            Box::new(CountingStore::default()),
        );
        c.put("k", b"v".to_vec());
        assert_eq!(c.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn nests_as_a_store() {
        let inner = TieredCache::new(MemoryStore::new(), CountingStore::default());
        let mut outer = TieredCache::new(MemoryStore::new(), inner);
        outer.fallback_mut().fallback_mut().put("k", b"deep".to_vec());

        assert_eq!(outer.get("k"), Some(b"deep".to_vec()));
        let (top, mut mid) = outer.into_parts();
        assert_eq!(top.len(), 1);
        assert_eq!(mid.primary().len(), 1);
        assert_eq!(mid.fallback_mut().get("k"), Some(b"deep".to_vec()));
    }

    #[test]
    fn works_with_borrowed_stores() {
        let mut primary = MemoryStore::new();
        let mut fallback = CountingStore::default();
        fallback.put("k", b"v".to_vec());
        {
            let mut c = TieredCache::new(&mut primary, &mut fallback);
            assert_eq!(c.get("k"), Some(b"v".to_vec()));
        }
        assert_eq!(primary.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn into_parts_returns_stores() {
        let mut c = cache();
        c.put("k", b"v".to_vec());
        let (p, f) = c.into_parts();
        assert_eq!(p.len(), 1);
        assert_eq!(f.map.len(), 1);
    }
}
