//! A two-tier key-value cache.

pub mod store;

use store::Store;

/// A fast primary store in front of a slower fallback store.
#[derive(Debug, Clone)]
pub struct TieredCache<P, F> {
    primary: P,
    fallback: F,
}

impl<P: Store, F: Store> TieredCache<P, F> {
    /// Combines `primary` and `fallback`.
    pub fn new(primary: P, fallback: F) -> Self {
        Self { primary, fallback }
    }

    /// Looks up `key`, promoting fallback hits into the primary.
    pub fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        if let Some(value) = self.primary.get(key) {
            return Some(value);
        }
        let value = self.fallback.get(key)?;
        self.primary.put(key, value.clone());
        Some(value)
    }

    /// Writes `value` to both stores.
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
