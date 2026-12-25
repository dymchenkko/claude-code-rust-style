//! The store abstraction (provided; do not modify).

use std::collections::HashMap;

/// A byte key-value store.
pub trait Store {
    /// Returns the value for `key`.
    fn get(&mut self, key: &str) -> Option<Vec<u8>>;
    /// Stores `value` under `key`.
    fn put(&mut self, key: &str, value: Vec<u8>);
    /// Removes `key`.
    fn delete(&mut self, key: &str);
}

/// A store backed by a `HashMap`.
#[derive(Debug, Clone, Default)]
pub struct MemoryStore {
    map: HashMap<String, Vec<u8>>,
}

impl MemoryStore {
    /// Creates an empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of keys stored.
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// True if no keys are stored.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

impl Store for MemoryStore {
    fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        self.map.get(key).cloned()
    }

    fn put(&mut self, key: &str, value: Vec<u8>) {
        self.map.insert(key.to_string(), value);
    }

    fn delete(&mut self, key: &str) {
        self.map.remove(key);
    }
}
