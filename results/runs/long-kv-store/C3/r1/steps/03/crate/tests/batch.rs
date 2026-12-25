use std::time::Duration;

use kvlite::clock::ManualClock;
use kvlite::{Batch, BatchError, Store};

fn store() -> (Store<ManualClock>, ManualClock) {
    let clock = ManualClock::new();
    (Store::new(clock.clone()), clock)
}

/// Snapshot of the given keys, for checking a store is unchanged.
fn snapshot(store: &Store<ManualClock>, keys: &[&str]) -> Vec<Option<Vec<u8>>> {
    keys.iter().map(|k| store.get(k)).collect()
}

#[test]
fn new_batch_is_empty() {
    let batch = Batch::new();
    assert!(batch.is_empty());
    assert_eq!(batch.len(), 0);
}

#[test]
fn empty_batch_applies_and_changes_nothing() {
    let (mut store, _) = store();
    store.set("a", b"1".to_vec());
    store.apply(Batch::new()).unwrap();
    assert_eq!(store.get("a"), Some(b"1".to_vec()));
    assert_eq!(store.len(), 1);
}

#[test]
fn puts_and_removes_are_applied() {
    let (mut store, _) = store();
    store.set("old", b"x".to_vec());
    store.set("keep", b"k".to_vec());

    let mut batch = Batch::new();
    batch.put("a", b"1".to_vec());
    batch.put(String::from("b"), b"2".to_vec());
    batch.remove("old");
    assert_eq!(batch.len(), 3);
    store.apply(batch).unwrap();

    assert_eq!(store.get("a"), Some(b"1".to_vec()));
    assert_eq!(store.get("b"), Some(b"2".to_vec()));
    assert_eq!(store.get("old"), None);
    assert_eq!(store.get("keep"), Some(b"k".to_vec()));
    assert_eq!(store.len(), 3);
}

#[test]
fn later_put_wins() {
    let (mut store, _) = store();
    let mut batch = Batch::new();
    batch.put("k", b"first".to_vec());
    batch.put("k", b"second".to_vec());
    store.apply(batch).unwrap();
    assert_eq!(store.get("k"), Some(b"second".to_vec()));
}

#[test]
fn put_then_remove_in_same_batch_succeeds() {
    let (mut store, _) = store();
    let mut batch = Batch::new();
    batch.put("k", b"v".to_vec());
    batch.remove("k");
    store.apply(batch).unwrap();
    assert_eq!(store.get("k"), None);
    assert!(store.is_empty());
}

#[test]
fn remove_then_put_in_same_batch_replaces() {
    let (mut store, clock) = store();
    store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
    let mut batch = Batch::new();
    batch.remove("k");
    batch.put("k", b"new".to_vec());
    store.apply(batch).unwrap();
    clock.advance_millis(100);
    assert_eq!(store.get("k"), Some(b"new".to_vec()), "put clears the old TTL");
}

#[test]
fn put_replaces_existing_ttl() {
    let (mut store, clock) = store();
    store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
    let mut batch = Batch::new();
    batch.put("k", b"new".to_vec());
    store.apply(batch).unwrap();
    clock.advance_millis(100);
    assert_eq!(store.get("k"), Some(b"new".to_vec()));
}

fn assert_rejected(err: &BatchError, key: &str, index: usize) {
    assert_eq!(err.key(), key);
    assert_eq!(err.index(), index);
    let msg = err.to_string();
    assert!(msg.contains(key) && msg.contains(&index.to_string()), "{msg}");
}

#[test]
fn removing_missing_key_rejects_whole_batch() {
    let (mut store, _) = store();
    store.set("a", b"1".to_vec());
    store.set("b", b"2".to_vec());
    let keys = ["a", "b", "c", "missing"];
    let before = snapshot(&store, &keys);

    let mut batch = Batch::new();
    batch.put("a", b"changed".to_vec());
    batch.remove("b");
    batch.put("c", b"3".to_vec());
    batch.remove("missing");
    batch.put("after", b"4".to_vec());
    let err = store.apply(batch).unwrap_err();

    assert_rejected(&err, "missing", 3);
    assert_eq!(snapshot(&store, &keys), before);
    assert_eq!(store.get("after"), None);
    assert_eq!(store.len(), 2);
}

#[test]
fn removing_expired_key_rejects_batch() {
    let (mut store, clock) = store();
    store.set_with_ttl("stale", b"x".to_vec(), Duration::from_millis(10));
    store.set("a", b"1".to_vec());
    clock.advance_millis(10);

    let mut batch = Batch::new();
    batch.put("a", b"changed".to_vec());
    batch.remove("stale");
    let err = store.apply(batch).unwrap_err();

    assert_rejected(&err, "stale", 1);
    assert_eq!(store.get("a"), Some(b"1".to_vec()));
}

#[test]
fn failed_batch_preserves_ttls() {
    let (mut store, clock) = store();
    store.set_with_ttl("t", b"v".to_vec(), Duration::from_millis(50));

    let mut batch = Batch::new();
    batch.put("t", b"forever".to_vec());
    batch.remove("missing");
    store.apply(batch).unwrap_err();

    clock.advance_millis(49);
    assert_eq!(store.get("t"), Some(b"v".to_vec()));
    clock.advance_millis(1);
    assert_eq!(store.get("t"), None, "original expiry must still apply");
}

#[test]
fn double_remove_rejected_at_second_remove() {
    let (mut store, _) = store();
    store.set("k", b"v".to_vec());
    let mut batch = Batch::new();
    batch.remove("k");
    batch.remove("k");
    let err = store.apply(batch).unwrap_err();
    assert_rejected(&err, "k", 1);
    assert_eq!(store.get("k"), Some(b"v".to_vec()));
}

#[test]
fn put_remove_remove_rejected() {
    let (mut store, _) = store();
    let mut batch = Batch::new();
    batch.put("k", b"v".to_vec());
    batch.remove("k");
    batch.remove("k");
    let err = store.apply(batch).unwrap_err();
    assert_rejected(&err, "k", 2);
    assert_eq!(store.get("k"), None);
    assert!(store.is_empty());
}

#[test]
fn first_failure_is_reported() {
    let (mut store, _) = store();
    let mut batch = Batch::new();
    batch.remove("first");
    batch.remove("second");
    assert_rejected(&store.apply(batch).unwrap_err(), "first", 0);
}

#[test]
fn unusual_keys_are_reported_exactly() {
    let (mut store, _) = store();
    let key = "line\nbreak \"quoted\" 🦀";
    let mut batch = Batch::new();
    batch.remove(key);
    let err = store.apply(batch).unwrap_err();
    assert_eq!(err.key(), key);
}

#[test]
fn cloned_batch_can_be_applied_to_another_store() {
    let (mut one, _) = store();
    let (mut two, _) = store();
    let mut batch = Batch::new();
    batch.put("k", b"v".to_vec());
    one.apply(batch.clone()).unwrap();
    two.apply(batch).unwrap();
    assert_eq!(one.get("k"), two.get("k"));
}

#[test]
fn batch_debug_does_not_leak_values() {
    let mut batch = Batch::new();
    batch.put("k", b"super-secret".to_vec());
    let rendered = format!("{batch:?}");
    assert!(rendered.contains("Batch"));
    assert!(!rendered.contains("super-secret"));
}

#[test]
fn types_are_send_sync() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<Batch>();
    assert_send_sync::<BatchError>();
}
