use crate::store::Store;

/// A cache combining a fast primary store with a slower fallback store.
///
/// The two tiers may be different [`Store`] types, for example a
/// [`MemoryStore`](crate::store::MemoryStore) in front of a disk or remote
/// store. The cache owns both.
///
/// - [`get`](Self::get) checks the primary first, then the fallback. A value
///   found only in the fallback is copied into the primary, so later reads of
///   the same key are served by the primary.
/// - [`put`](Self::put) writes the value to both tiers.
/// - [`delete`](Self::delete) removes the key from both tiers.
///
/// `TieredCache` itself implements [`Store`], so caches can be stacked to form
/// more than two tiers.
///
/// # Examples
///
/// ```
/// use tiered::TieredCache;
/// use tiered::store::{MemoryStore, Store};
///
/// // Pretend this is a slow disk store that already holds some data.
/// let mut disk = MemoryStore::new();
/// disk.put("config", b"v1".to_vec());
///
/// let mut cache = TieredCache::new(MemoryStore::new(), disk);
///
/// // The first read falls through to the fallback and promotes the value.
/// assert_eq!(cache.get("config"), Some(b"v1".to_vec()));
/// assert_eq!(cache.primary_mut().get("config"), Some(b"v1".to_vec()));
/// ```
#[derive(Debug, Clone, Default)]
pub struct TieredCache<P, F> {
    primary: P,
    fallback: F,
}

impl<P: Store, F: Store> TieredCache<P, F> {
    /// Creates a cache with `primary` in front of `fallback`.
    pub fn new(primary: P, fallback: F) -> Self {
        Self { primary, fallback }
    }

    /// Returns the value for `key`, checking the primary before the fallback.
    ///
    /// On a fallback hit the value is also written into the primary. Returns
    /// `None` if neither tier holds `key`.
    pub fn get(&mut self, key: impl AsRef<str>) -> Option<Vec<u8>> {
        let key = key.as_ref();
        if let Some(value) = self.primary.get(key) {
            return Some(value);
        }
        let value = self.fallback.get(key)?;
        self.primary.put(key, value.clone());
        Some(value)
    }

    /// Stores `value` under `key` in both tiers.
    ///
    /// The fallback is written first, then the primary.
    pub fn put(&mut self, key: impl AsRef<str>, value: Vec<u8>) {
        let key = key.as_ref();
        self.fallback.put(key, value.clone());
        self.primary.put(key, value);
    }

    /// Removes `key` from both tiers.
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
    /// Writing through this reference bypasses the fallback tier.
    pub fn primary_mut(&mut self) -> &mut P {
        &mut self.primary
    }

    /// Returns a shared reference to the fallback store.
    pub fn fallback(&self) -> &F {
        &self.fallback
    }

    /// Returns a mutable reference to the fallback store.
    ///
    /// Writing through this reference bypasses the primary tier, which may
    /// then serve stale values for keys it already holds.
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
