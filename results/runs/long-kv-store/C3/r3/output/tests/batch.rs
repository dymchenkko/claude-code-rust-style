use std::time::Duration;

use kvlite::clock::ManualClock;
use kvlite::{Batch, Store};

/// A store holding a permanent key, a key with a TTL, and an expired entry.
fn populated() -> (Store<ManualClock>, ManualClock) {
    let clock = ManualClock::new();
    let mut store = Store::new(clock.clone());
    store.set("a", b"1");
    store.set_with_ttl("ttl", b"t", Duration::from_millis(100));
    store.set_with_ttl("expired", b"x", Duration::from_millis(10));
    clock.advance_millis(10);
    (store, clock)
}

/// Asserts `store` still matches [`populated`], including the TTL key's deadline.
fn assert_untouched(store: &Store<ManualClock>, clock: &ManualClock) {
    assert_eq!(store.len(), 2);
    assert_eq!(store.get("a"), Some(b"1".to_vec()));
    assert_eq!(store.get("ttl"), Some(b"t".to_vec()));
    assert_eq!(store.get("expired"), None);
    assert_eq!(store.get("new"), None);
    clock.advance_millis(89);
    assert_eq!(store.get("ttl"), Some(b"t".to_vec()));
    clock.advance_millis(1);
    assert_eq!(store.get("ttl"), None);
}

fn batch<const N: usize>(ops: [(&str, Option<&[u8]>); N]) -> Batch {
    let mut batch = Batch::new();
    for (key, value) in ops {
        match value {
            Some(value) => batch.put(key, value),
            None => batch.remove(key),
        }
    }
    batch
}

const PUT: Option<&[u8]> = Some(b"v");
const REMOVE: Option<&[u8]> = None;

#[test]
fn new_batch_is_empty_and_counts_changes() {
    let mut b = Batch::new();
    assert!(b.is_empty());
    b.put("k", vec![1]);
    b.remove("k");
    assert_eq!(b.len(), 2);
    assert!(!b.is_empty());
}

#[test]
fn empty_batch_changes_nothing() {
    let (mut store, clock) = populated();
    store.apply(Batch::new()).unwrap();
    assert_untouched(&store, &clock);
}

#[test]
fn recording_changes_does_not_touch_the_store() {
    let (store, clock) = populated();
    let _pending = batch([("a", REMOVE), ("new", PUT)]);
    assert_untouched(&store, &clock);
}

#[test]
fn puts_and_removes_are_applied() {
    let (mut store, _) = populated();
    store
        .apply(batch([
            ("new", Some(b"n")),
            ("a", Some(b"2")),
            ("ttl", REMOVE),
        ]))
        .unwrap();
    assert_eq!(store.get("new"), Some(b"n".to_vec()));
    assert_eq!(store.get("a"), Some(b"2".to_vec()));
    assert_eq!(store.get("ttl"), None);
    assert_eq!(store.len(), 2);
}

#[test]
fn put_clears_existing_ttl() {
    let (mut store, clock) = populated();
    store.apply(batch([("ttl", Some(b"forever"))])).unwrap();
    clock.advance_millis(1_000);
    assert_eq!(store.get("ttl"), Some(b"forever".to_vec()));
}

#[test]
fn put_revives_expired_key() {
    let (mut store, _) = populated();
    store.apply(batch([("expired", PUT)])).unwrap();
    assert_eq!(store.get("expired"), Some(b"v".to_vec()));
}

#[test]
fn changes_apply_in_order() {
    let (mut store, _) = populated();
    store
        .apply(batch([
            ("k", Some(b"first")),
            ("k", Some(b"second")),
            ("gone", PUT),
            ("gone", REMOVE),
            ("a", REMOVE),
            ("a", Some(b"back")),
        ]))
        .unwrap();
    assert_eq!(store.get("k"), Some(b"second".to_vec()));
    assert_eq!(store.get("gone"), None);
    assert_eq!(store.get("a"), Some(b"back".to_vec()));
}

#[test]
fn key_put_earlier_in_batch_can_be_removed() {
    let (mut store, _) = populated();
    store.apply(batch([("new", PUT), ("new", REMOVE)])).unwrap();
    assert_eq!(store.get("new"), None);
}

#[test]
fn expired_key_put_earlier_in_batch_can_be_removed() {
    let (mut store, _) = populated();
    store
        .apply(batch([("expired", PUT), ("expired", REMOVE)]))
        .unwrap();
    assert_eq!(store.get("expired"), None);
}

#[test]
fn removing_missing_key_fails_and_changes_nothing() {
    let (mut store, clock) = populated();
    let err = store
        .apply(batch([
            ("new", PUT),
            ("a", Some(b"changed")),
            ("ttl", REMOVE),
            ("missing", REMOVE),
            ("later", PUT),
        ]))
        .unwrap_err();
    assert_eq!(err.key(), "missing");
    assert_eq!(err.index(), 3);
    assert_eq!(store.get("later"), None);
    assert_untouched(&store, &clock);
}

#[test]
fn removing_expired_key_fails() {
    let (mut store, clock) = populated();
    let err = store.apply(batch([("expired", REMOVE)])).unwrap_err();
    assert_eq!(err.key(), "expired");
    assert_eq!(err.index(), 0);
    assert_untouched(&store, &clock);
}

#[test]
fn removing_key_twice_fails_at_second_removal() {
    let (mut store, clock) = populated();
    let err = store
        .apply(batch([("a", REMOVE), ("a", REMOVE)]))
        .unwrap_err();
    assert_eq!(err.key(), "a");
    assert_eq!(err.index(), 1);
    assert_untouched(&store, &clock);
}

#[test]
fn removal_before_put_of_same_key_fails() {
    let (mut store, clock) = populated();
    let err = store
        .apply(batch([("new", REMOVE), ("new", PUT)]))
        .unwrap_err();
    assert_eq!((err.key(), err.index()), ("new", 0));
    assert_untouched(&store, &clock);
}

#[test]
fn first_failing_removal_is_reported() {
    let (mut store, _) = populated();
    let err = store
        .apply(batch([("x", REMOVE), ("y", REMOVE)]))
        .unwrap_err();
    assert_eq!(err.key(), "x");
}

#[test]
fn key_with_special_characters_is_reported_exactly() {
    let (mut store, _) = populated();
    let key = "line\nbreak \"quoted\" 🔑";
    let err = store.apply(batch([(key, REMOVE)])).unwrap_err();
    assert_eq!(err.key(), key);
}

#[test]
fn error_message_names_the_key() {
    let (mut store, _) = populated();
    let err = store.apply(batch([("user:7", REMOVE)])).unwrap_err();
    let message = err.to_string();
    assert!(message.contains("user:7"), "{message}");
    let _: &dyn std::error::Error = &err;
}

#[test]
fn ttl_key_expiring_just_now_cannot_be_removed() {
    let (mut store, clock) = populated();
    clock.advance_millis(90);
    let err = store
        .apply(batch([("a", REMOVE), ("ttl", REMOVE)]))
        .unwrap_err();
    assert_eq!(err.key(), "ttl");
    assert_eq!(store.get("a"), Some(b"1".to_vec()));
}
