//! Integration tests for `TieredCache`.

use std::collections::BTreeMap;

use tiered::TieredCache;
use tiered::store::{MemoryStore, Store};

/// A user-defined store, distinct from `MemoryStore`, that counts reads.
#[derive(Debug, Default)]
struct CountingStore {
    map: BTreeMap<String, Vec<u8>>,
    gets: usize,
}

impl CountingStore {
    fn with(entries: &[(&str, &[u8])]) -> Self {
        Self {
            map: entries
                .iter()
                .map(|(k, v)| ((*k).to_string(), v.to_vec()))
                .collect(),
            gets: 0,
        }
    }

    fn contains(&self, key: &str) -> bool {
        self.map.contains_key(key)
    }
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

#[test]
fn get_prefers_primary_and_skips_fallback() {
    let mut primary = MemoryStore::new();
    primary.put("k", b"fast".to_vec());
    let fallback = CountingStore::with(&[("k", b"slow")]);
    let mut cache = TieredCache::new(primary, fallback);

    assert_eq!(cache.get("k"), Some(b"fast".to_vec()));
    assert_eq!(cache.fallback().gets, 0);
}

#[test]
fn get_promotes_fallback_hit_into_primary() {
    let fallback = CountingStore::with(&[("k", b"v")]);
    let mut cache = TieredCache::new(MemoryStore::new(), fallback);

    assert_eq!(cache.get("k"), Some(b"v".to_vec()));
    assert_eq!(cache.primary().len(), 1);

    // Second read is served from the primary.
    assert_eq!(cache.get("k"), Some(b"v".to_vec()));
    assert_eq!(cache.fallback().gets, 1);
}

#[test]
fn get_miss_returns_none_and_leaves_primary_empty() {
    let mut cache = TieredCache::new(MemoryStore::new(), CountingStore::default());

    assert_eq!(cache.get("missing"), None);
    assert!(cache.primary().is_empty());
}

#[test]
fn put_writes_both_stores() {
    let mut cache = TieredCache::new(MemoryStore::new(), CountingStore::default());
    cache.put("k", b"v".to_vec());

    let (mut primary, mut fallback) = cache.into_parts();
    assert_eq!(primary.get("k"), Some(b"v".to_vec()));
    assert_eq!(fallback.get("k"), Some(b"v".to_vec()));
}

#[test]
fn put_overwrites_existing_value_in_both_stores() {
    let mut primary = MemoryStore::new();
    primary.put("k", b"old".to_vec());
    let fallback = CountingStore::with(&[("k", b"old")]);
    let mut cache = TieredCache::new(primary, fallback);

    cache.put("k", b"new".to_vec());

    assert_eq!(cache.get("k"), Some(b"new".to_vec()));
    let (_, mut fallback) = cache.into_parts();
    assert_eq!(fallback.get("k"), Some(b"new".to_vec()));
}

#[test]
fn delete_removes_from_both_stores() {
    let mut primary = MemoryStore::new();
    primary.put("k", b"v".to_vec());
    let fallback = CountingStore::with(&[("k", b"v")]);
    let mut cache = TieredCache::new(primary, fallback);

    cache.delete("k");

    assert!(cache.primary().is_empty());
    assert!(!cache.fallback().contains("k"));
    assert_eq!(cache.get("k"), None);
}

#[test]
fn delete_of_promoted_key_does_not_resurrect_it() {
    let fallback = CountingStore::with(&[("k", b"v")]);
    let mut cache = TieredCache::new(MemoryStore::new(), fallback);

    assert!(cache.get("k").is_some());
    cache.delete("k");
    assert_eq!(cache.get("k"), None);
}

#[test]
fn keys_accept_owned_strings() {
    let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
    let key = String::from("k");

    cache.put(&key, b"v".to_vec());
    assert_eq!(cache.get(key.clone()), Some(b"v".to_vec()));
    cache.delete(key);
    assert!(cache.primary().is_empty());
}
