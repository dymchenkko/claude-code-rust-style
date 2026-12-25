//! A cache that layers a fast primary store over a slower fallback store.

use crate::store::Store;

/// Combines a fast `primary` store with a slower `fallback` store.
///
/// Reads check the primary first and fall back to the fallback store; values
/// found only in the fallback are copied into the primary. Writes and deletes
/// go to both stores.
///
/// The two stores may be different types, e.g. a
/// [`MemoryStore`](crate::store::MemoryStore) in front of a disk store.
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
    /// A value found only in the fallback store is copied into the primary.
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
    /// The fallback is written first so the primary never holds a value the
    /// fallback has not seen.
    pub fn put(&mut self, key: &str, value: Vec<u8>) {
        self.fallback.put(key, value.clone());
        self.primary.put(key, value);
    }

    /// Removes `key` from both stores.
    ///
    /// The primary is cleared first so a stale value is never served from it
    /// after the fallback has dropped the key.
    pub fn delete(&mut self, key: &str) {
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

/// Lets boxed stores (including `Box<dyn Store>`) be used as tiers, for
/// choosing store types at runtime.
impl<S: Store + ?Sized> Store for Box<S> {
    fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        (**self).get(key)
    }
    fn put(&mut self, key: &str, value: Vec<u8>) {
        (**self).put(key, value);
    }
    fn delete(&mut self, key: &str) {
        (**self).delete(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryStore;

    /// A store of a different type that records how often it is read.
    #[derive(Default)]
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

    fn cache() -> TieredCache<MemoryStore, CountingStore> {
        TieredCache::new(MemoryStore::new(), CountingStore::default())
    }

    #[test]
    fn get_missing_returns_none_and_copies_nothing() {
        let mut c = cache();
        assert_eq!(c.get("k"), None);
        assert!(c.primary().is_empty());
    }

    #[test]
    fn put_writes_to_both_stores() {
        let mut c = cache();
        c.put("k", b"v".to_vec());
        let (mut p, mut f) = c.into_parts();
        assert_eq!(p.get("k"), Some(b"v".to_vec()));
        assert_eq!(f.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn primary_hit_does_not_touch_fallback() {
        let mut c = cache();
        c.put("k", b"v".to_vec());
        assert_eq!(c.get("k"), Some(b"v".to_vec()));
        assert_eq!(c.fallback().gets, 0);
    }

    #[test]
    fn primary_value_wins_over_fallback() {
        let mut primary = MemoryStore::new();
        primary.put("k", b"fast".to_vec());
        let mut fallback = CountingStore::default();
        fallback.put("k", b"slow".to_vec());
        let mut c = TieredCache::new(primary, fallback);
        assert_eq!(c.get("k"), Some(b"fast".to_vec()));
    }

    #[test]
    fn fallback_hit_is_copied_into_primary() {
        let mut fallback = CountingStore::default();
        fallback.put("k", b"v".to_vec());
        let mut c = TieredCache::new(MemoryStore::new(), fallback);

        assert_eq!(c.get("k"), Some(b"v".to_vec()));
        assert_eq!(c.fallback().gets, 1);
        assert_eq!(c.primary().len(), 1);

        // Second read is served by the primary.
        assert_eq!(c.get("k"), Some(b"v".to_vec()));
        assert_eq!(c.fallback().gets, 1);
    }

    #[test]
    fn put_overwrites_in_both_stores() {
        let mut c = cache();
        c.put("k", b"old".to_vec());
        c.put("k", b"new".to_vec());
        let (mut p, mut f) = c.into_parts();
        assert_eq!(p.get("k"), Some(b"new".to_vec()));
        assert_eq!(f.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn delete_removes_from_both_stores() {
        let mut c = cache();
        c.put("k", b"v".to_vec());
        c.put("other", b"x".to_vec());
        c.delete("k");
        assert_eq!(c.get("k"), None);
        assert_eq!(c.get("other"), Some(b"x".to_vec()));
        let (mut p, mut f) = c.into_parts();
        assert_eq!(p.get("k"), None);
        assert_eq!(f.get("k"), None);
    }

    #[test]
    fn delete_missing_key_is_noop() {
        let mut c = cache();
        c.delete("nope");
        assert_eq!(c.get("nope"), None);
    }

    #[test]
    fn works_with_trait_objects() {
        let mut c: TieredCache<Box<dyn Store>, Box<dyn Store>> = TieredCache::new(
            Box::new(MemoryStore::new()),
            Box::new(CountingStore::default()),
        );
        c.put("k", b"v".to_vec());
        assert_eq!(c.get("k"), Some(b"v".to_vec()));
    }
}
