use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use tiered::TieredCache;
use tiered::store::{MemoryStore, Store};

/// Operation observed by a [`RecordingStore`].
#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Get(String),
    Put(String, Vec<u8>),
    Delete(String),
}

/// A store of a different type than `MemoryStore` that logs every call.
///
/// The log is shared so tests can inspect it after the store is moved into
/// the cache.
#[derive(Debug, Default)]
struct RecordingStore {
    map: HashMap<String, Vec<u8>>,
    log: Rc<RefCell<Vec<Op>>>,
}

impl RecordingStore {
    fn with_log() -> (Self, Rc<RefCell<Vec<Op>>>) {
        let store = Self::default();
        let log = Rc::clone(&store.log);
        (store, log)
    }
}

impl Store for RecordingStore {
    fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        self.log.borrow_mut().push(Op::Get(key.to_owned()));
        self.map.get(key).cloned()
    }

    fn put(&mut self, key: &str, value: Vec<u8>) {
        self.log.borrow_mut().push(Op::Put(key.to_owned(), value.clone()));
        self.map.insert(key.to_owned(), value);
    }

    fn delete(&mut self, key: &str) {
        self.log.borrow_mut().push(Op::Delete(key.to_owned()));
        self.map.remove(key);
    }
}

#[test]
fn get_missing_key_returns_none_and_promotes_nothing() {
    let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
    assert_eq!(cache.get("missing"), None);
    assert!(cache.primary().is_empty());
}

#[test]
fn primary_hit_does_not_consult_fallback() {
    let (fallback, log) = RecordingStore::with_log();
    let mut primary = MemoryStore::new();
    primary.put("k", b"fast".to_vec());

    let mut cache = TieredCache::new(primary, fallback);
    assert_eq!(cache.get("k"), Some(b"fast".to_vec()));
    assert!(log.borrow().is_empty());
}

#[test]
fn primary_value_wins_over_fallback_value() {
    let mut primary = MemoryStore::new();
    primary.put("k", b"primary".to_vec());
    let mut fallback = MemoryStore::new();
    fallback.put("k", b"fallback".to_vec());

    let mut cache = TieredCache::new(primary, fallback);
    assert_eq!(cache.get("k"), Some(b"primary".to_vec()));
}

#[test]
fn fallback_hit_is_promoted_into_primary() {
    let (mut fallback, fallback_log) = RecordingStore::with_log();
    fallback.put("k", b"slow".to_vec());
    fallback_log.borrow_mut().clear();

    let mut cache = TieredCache::new(MemoryStore::new(), fallback);
    assert_eq!(cache.get("k"), Some(b"slow".to_vec()));
    assert_eq!(cache.primary_mut().get("k"), Some(b"slow".to_vec()));
    assert_eq!(*fallback_log.borrow(), [Op::Get("k".into())]);

    // Second read is served by the primary alone.
    assert_eq!(cache.get("k"), Some(b"slow".to_vec()));
    assert_eq!(fallback_log.borrow().len(), 1);
}

#[test]
fn put_writes_to_both_tiers() {
    let (primary, primary_log) = RecordingStore::with_log();
    let mut cache = TieredCache::new(primary, MemoryStore::new());

    cache.put("k", b"v".to_vec());

    assert_eq!(*primary_log.borrow(), [Op::Put("k".into(), b"v".to_vec())]);
    assert_eq!(cache.fallback_mut().get("k"), Some(b"v".to_vec()));
}

#[test]
fn put_overwrites_existing_value_in_both_tiers() {
    let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
    cache.put("k", b"old".to_vec());
    cache.put("k", b"new".to_vec());

    let (mut primary, mut fallback) = cache.into_parts();
    assert_eq!(primary.get("k"), Some(b"new".to_vec()));
    assert_eq!(fallback.get("k"), Some(b"new".to_vec()));
}

#[test]
fn delete_removes_from_both_tiers() {
    let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
    cache.put("k", b"v".to_vec());
    cache.put("other", b"x".to_vec());

    cache.delete("k");

    assert_eq!(cache.get("k"), None);
    assert_eq!(cache.get("other"), Some(b"x".to_vec()));
    assert_eq!(cache.primary().len(), 1);
    assert_eq!(cache.fallback().len(), 1);
}

#[test]
fn delete_of_fallback_only_key_prevents_resurrection() {
    let mut fallback = MemoryStore::new();
    fallback.put("k", b"v".to_vec());
    let mut cache = TieredCache::new(MemoryStore::new(), fallback);

    cache.delete("k");

    assert_eq!(cache.get("k"), None);
    assert!(cache.primary().is_empty());
}

#[test]
fn accepts_owned_and_borrowed_keys() {
    let mut cache = TieredCache::new(MemoryStore::new(), MemoryStore::new());
    let key = String::from("k");
    cache.put(&key, b"v".to_vec());
    assert_eq!(cache.get(key.clone()), Some(b"v".to_vec()));
    cache.delete(key);
    assert_eq!(cache.get("k"), None);
}

#[test]
fn caches_can_be_stacked_into_three_tiers() {
    let mut l3 = MemoryStore::new();
    l3.put("k", b"deep".to_vec());
    let lower = TieredCache::new(MemoryStore::new(), l3);
    let mut cache = TieredCache::new(MemoryStore::new(), lower);

    assert_eq!(cache.get("k"), Some(b"deep".to_vec()));

    let (top, lower) = cache.into_parts();
    let (middle, _) = lower.into_parts();
    assert_eq!(top.len(), 1);
    assert_eq!(middle.len(), 1);
}
