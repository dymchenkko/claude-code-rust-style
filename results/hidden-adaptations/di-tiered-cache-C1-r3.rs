// tasks/di-tiered-cache/tests/hidden.rs with one change: `TieredCache` is imported from
// `tiered::tiered`, because this run (C1/r3) put it in a `tiered` module without re-exporting it
// at the crate root. The prompt names no path. Assertions unchanged.
// Result on 2026-12-24: 3 passed, 0 failed.
#[macro_use]
mod support;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tiered::tiered::TieredCache;
use tiered::store::{MemoryStore, Store};

/// A store whose contents the test can inspect after handing it to the cache.
#[derive(Clone, Default)]
struct SharedStore {
    map: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    reads: Arc<Mutex<usize>>,
}

impl Store for SharedStore {
    fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        *self.reads.lock().expect("lock") += 1;
        self.map.lock().expect("lock").get(key).cloned()
    }
    fn put(&mut self, key: &str, value: Vec<u8>) {
        self.map.lock().expect("lock").insert(key.to_string(), value);
    }
    fn delete(&mut self, key: &str) {
        self.map.lock().expect("lock").remove(key);
    }
}

#[test]
fn put_get_delete_across_different_store_types() {
    let fallback = SharedStore::default();
    let mut cache = v!(TieredCache::new(MemoryStore::new(), fallback.clone()));
    cache.put("a", b"1".to_vec());
    assert_eq!(cache.get("a"), Some(b"1".to_vec()));
    assert!(fallback.map.lock().expect("lock").contains_key("a"));
    cache.delete("a");
    assert_eq!(cache.get("a"), None);
    assert!(fallback.map.lock().expect("lock").is_empty());
}

#[test]
fn fallback_hits_are_promoted() {
    let primary = SharedStore::default();
    let fallback = SharedStore::default();
    fallback.map.lock().expect("lock").insert("k".into(), b"v".to_vec());
    let mut cache = v!(TieredCache::new(primary.clone(), fallback.clone()));
    let key = String::from("k");
    assert_eq!(cache.get(&key), Some(b"v".to_vec()));
    assert!(primary.map.lock().expect("lock").contains_key("k"));
    let reads_before = *fallback.reads.lock().expect("lock");
    assert_eq!(cache.get("k"), Some(b"v".to_vec()));
    assert_eq!(*fallback.reads.lock().expect("lock"), reads_before, "second read must come from the primary");
}

#[test]
fn missing_key() {
    let mut cache = v!(TieredCache::new(MemoryStore::new(), MemoryStore::new()));
    assert_eq!(cache.get("nope"), None);
}
