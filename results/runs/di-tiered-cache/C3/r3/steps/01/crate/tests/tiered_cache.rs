//! Behavioral tests for `TieredCache`.

use std::collections::HashMap;

use tiered::TieredCache;
use tiered::store::{MemoryStore, Store};

/// A store of a different type than `MemoryStore` that counts `get` calls,
/// standing in for a slow user-provided store (disk, remote, ...).
#[derive(Debug, Default)]
struct CountingStore {
    map: HashMap<String, Vec<u8>>,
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

fn store_with(key: &str, value: &[u8]) -> MemoryStore {
    let mut s = MemoryStore::new();
    s.put(key, value.to_vec());
    s
}

#[test]
fn get_missing_everywhere_returns_none_and_fills_nothing() {
    let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
    assert_eq!(cache.get("nope"), None);
    assert!(cache.primary().is_empty());
}

#[test]
fn primary_hit_does_not_consult_fallback() {
    let mut cache = TieredCache::new(store_with("k", b"fast"), CountingStore::default());
    assert_eq!(cache.get("k"), Some(b"fast".to_vec()));
    assert_eq!(cache.fallback().gets, 0);
}

#[test]
fn primary_value_wins_over_fallback_value() {
    let mut cache = TieredCache::new(store_with("k", b"primary"), store_with("k", b"fallback"));
    assert_eq!(cache.get("k"), Some(b"primary".to_vec()));
}

#[test]
fn fallback_hit_is_copied_into_primary() {
    let mut fallback = CountingStore::default();
    fallback.put("k", b"slow".to_vec());
    let mut cache = TieredCache::new(MemoryStore::new(), fallback);

    assert_eq!(cache.get("k"), Some(b"slow".to_vec()));
    assert_eq!(cache.primary_mut().get("k"), Some(b"slow".to_vec()));
    assert_eq!(cache.fallback().gets, 1);

    // Second read is served by the primary.
    assert_eq!(cache.get("k"), Some(b"slow".to_vec()));
    assert_eq!(cache.fallback().gets, 1);
}

#[test]
fn put_writes_to_both_stores() {
    let mut cache = TieredCache::new(MemoryStore::new(), CountingStore::default());
    cache.put("k", b"v".to_vec());

    let (mut primary, mut fallback) = cache.into_parts();
    assert_eq!(primary.get("k"), Some(b"v".to_vec()));
    assert_eq!(fallback.get("k"), Some(b"v".to_vec()));
}

#[test]
fn put_overwrites_existing_values_in_both_stores() {
    let mut cache = TieredCache::new(store_with("k", b"old"), store_with("k", b"old"));
    cache.put("k", b"new".to_vec());

    let (mut primary, mut fallback) = cache.into_parts();
    assert_eq!(primary.get("k"), Some(b"new".to_vec()));
    assert_eq!(fallback.get("k"), Some(b"new".to_vec()));
}

#[test]
fn delete_removes_from_both_stores() {
    let mut cache = TieredCache::new(store_with("k", b"v"), store_with("k", b"v"));
    cache.delete("k");

    assert_eq!(cache.get("k"), None);
    assert!(cache.primary().is_empty());
    assert!(cache.fallback().is_empty());
}

#[test]
fn delete_of_missing_key_is_a_no_op() {
    let mut cache = TieredCache::new(store_with("a", b"1"), store_with("a", b"1"));
    cache.delete("b");
    assert_eq!(cache.get("a"), Some(b"1".to_vec()));
}

#[test]
fn data_survives_losing_the_primary() {
    let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
    cache.put("k", b"v".to_vec());

    let (_, fallback) = cache.into_parts();
    let mut fresh = TieredCache::new(MemoryStore::new(), fallback);
    assert_eq!(fresh.get("k"), Some(b"v".to_vec()));
}

#[test]
fn accepts_owned_string_keys() {
    let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
    let key = String::from("owned");
    cache.put(&key, b"v".to_vec());
    assert_eq!(cache.get(key), Some(b"v".to_vec()));
}

#[test]
fn cache_is_usable_as_a_store_and_can_be_stacked() {
    fn roundtrip(store: &mut impl Store) -> Option<Vec<u8>> {
        store.put("k", b"v".to_vec());
        store.get("k")
    }

    let inner = TieredCache::new(MemoryStore::new(), MemoryStore::new());
    let mut outer = TieredCache::new(MemoryStore::new(), inner);
    assert_eq!(roundtrip(&mut outer), Some(b"v".to_vec()));
    assert_eq!(outer.fallback().fallback().len(), 1);
}
