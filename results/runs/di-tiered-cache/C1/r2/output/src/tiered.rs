//! A cache that layers a fast primary store over a slower fallback store.

use crate::store::Store;

/// A two-tier cache combining a fast `primary` store with a slower
/// `fallback` store.
///
/// Reads check the primary first and fall back to the fallback store; values
/// found only in the fallback are copied into the primary. Writes and deletes
/// go to both stores.
///
/// The two stores may be different types, e.g. a
/// [`MemoryStore`](crate::store::MemoryStore) in front of a disk store.
///
/// # Examples
///
/// ```
/// use tiered::TieredCache;
/// use tiered::store::MemoryStore;
///
/// let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
/// cache.put("answer", b"42".to_vec());
/// assert_eq!(cache.get("answer"), Some(b"42".to_vec()));
/// ```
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
    pub fn put(&mut self, key: &str, value: Vec<u8>) {
        // Write the durable tier first so the primary never holds a value the
        // fallback has not seen.
        self.fallback.put(key, value.clone());
        self.primary.put(key, value);
    }

    /// Removes `key` from both stores.
    pub fn delete(&mut self, key: &str) {
        self.primary.delete(key);
        self.fallback.delete(key);
    }

    /// Returns a shared reference to the primary store.
    pub fn primary(&self) -> &P {
        &self.primary
    }

    /// Returns a shared reference to the fallback store.
    pub fn fallback(&self) -> &F {
        &self.fallback
    }

    /// Consumes the cache and returns the `(primary, fallback)` stores.
    pub fn into_inner(self) -> (P, F) {
        (self.primary, self.fallback)
    }
}

/// Lets a `TieredCache` be used anywhere a `Store` is expected, including as
/// a tier of another `TieredCache`.
impl<P: Store, F: Store> Store for TieredCache<P, F> {
    fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        TieredCache::get(self, key)
    }

    fn put(&mut self, key: &str, value: Vec<u8>) {
        TieredCache::put(self, key, value);
    }

    fn delete(&mut self, key: &str) {
        TieredCache::delete(self, key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryStore;

    /// A store of a different type from `MemoryStore` that records how many
    /// times each operation was called.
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

    fn fallback_with(key: &str, value: &[u8]) -> CountingStore {
        let mut store = CountingStore::default();
        store.inner.put(key, value.to_vec());
        store
    }

    #[test]
    fn get_missing_key_returns_none() {
        let mut cache = TieredCache::new(MemoryStore::new(), CountingStore::default());

        assert_eq!(cache.get("missing"), None);
        assert!(cache.primary().is_empty());
    }

    #[test]
    fn get_hit_in_primary_skips_fallback() {
        let mut primary = MemoryStore::new();
        primary.put("k", b"primary".to_vec());
        let mut cache = TieredCache::new(primary, fallback_with("k", b"fallback"));

        assert_eq!(cache.get("k"), Some(b"primary".to_vec()));
        assert_eq!(cache.fallback().gets, 0);
    }

    #[test]
    fn get_hit_in_fallback_copies_into_primary() {
        let mut cache = TieredCache::new(MemoryStore::new(), fallback_with("k", b"v"));

        assert_eq!(cache.get("k"), Some(b"v".to_vec()));
        let (mut primary, _) = cache.into_inner();
        assert_eq!(primary.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn get_after_promotion_is_served_by_primary() {
        let mut cache = TieredCache::new(MemoryStore::new(), fallback_with("k", b"v"));

        cache.get("k");
        cache.get("k");
        assert_eq!(cache.fallback().gets, 1);
    }

    #[test]
    fn put_writes_to_both_stores() {
        let mut cache = TieredCache::new(MemoryStore::new(), CountingStore::default());

        cache.put("k", b"v".to_vec());

        let (mut primary, mut fallback) = cache.into_inner();
        assert_eq!(primary.get("k"), Some(b"v".to_vec()));
        assert_eq!(fallback.inner.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn put_overwrites_existing_value() {
        let mut cache = TieredCache::new(MemoryStore::new(), CountingStore::default());

        cache.put("k", b"old".to_vec());
        cache.put("k", b"new".to_vec());

        assert_eq!(cache.get("k"), Some(b"new".to_vec()));
        let (_, mut fallback) = cache.into_inner();
        assert_eq!(fallback.inner.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn delete_removes_from_both_stores() {
        let mut cache = TieredCache::new(MemoryStore::new(), CountingStore::default());
        cache.put("k", b"v".to_vec());

        cache.delete("k");

        assert_eq!(cache.get("k"), None);
        let (primary, mut fallback) = cache.into_inner();
        assert!(primary.is_empty());
        assert_eq!(fallback.inner.get("k"), None);
    }

    #[test]
    fn delete_missing_key_is_a_no_op() {
        let mut cache = TieredCache::new(MemoryStore::new(), CountingStore::default());

        cache.delete("missing");

        assert_eq!(cache.fallback().deletes, 1);
        assert!(cache.primary().is_empty());
    }

    #[test]
    fn delete_removes_fallback_only_key() {
        let mut cache = TieredCache::new(MemoryStore::new(), fallback_with("k", b"v"));

        cache.delete("k");

        assert_eq!(cache.get("k"), None);
    }

    #[test]
    fn empty_key_and_value_round_trip() {
        let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());

        cache.put("", Vec::new());

        assert_eq!(cache.get(""), Some(Vec::new()));
    }

    #[test]
    fn nests_as_a_store() {
        let inner = TieredCache::new(MemoryStore::new(), fallback_with("k", b"v"));
        let mut outer = TieredCache::new(MemoryStore::new(), inner);

        assert_eq!(outer.get("k"), Some(b"v".to_vec()));
        let (mut l1, inner) = outer.into_inner();
        let (mut l2, _) = inner.into_inner();
        assert_eq!(l1.get("k"), Some(b"v".to_vec()));
        assert_eq!(l2.get("k"), Some(b"v".to_vec()));
    }
}
