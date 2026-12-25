use std::time::Duration;

use kvlite::clock::ManualClock;
use kvlite::{Batch, BatchError, Store};

fn store() -> (Store<ManualClock>, ManualClock) {
    let clock = ManualClock::new();
    (Store::new(clock.clone()), clock)
}

fn batch(build: impl FnOnce(&mut Batch)) -> Batch {
    let mut batch = Batch::new();
    build(&mut batch);
    batch
}

/// A store with a permanent key, a TTL key and an expired key.
fn seeded() -> (Store<ManualClock>, ManualClock) {
    let (mut store, clock) = store();
    store.set("perm", b"p".to_vec());
    store.set_with_ttl("ttl", b"t".to_vec(), Duration::from_millis(100));
    store.set_with_ttl("expired", b"e".to_vec(), Duration::from_millis(10));
    clock.advance_millis(10);
    (store, clock)
}

/// Asserts `store` still matches the state built by [`seeded`], including expiry.
fn assert_seeded_unchanged(store: &Store<ManualClock>, clock: &ManualClock) {
    assert_eq!(store.get("perm"), Some(b"p".to_vec()));
    assert_eq!(store.get("ttl"), Some(b"t".to_vec()));
    assert_eq!(store.get("expired"), None);
    assert_eq!(store.get("new"), None);
    assert_eq!(store.len(), 2);
    clock.advance_millis(89);
    assert_eq!(store.get("ttl"), Some(b"t".to_vec()));
    clock.advance_millis(1);
    assert_eq!(store.get("ttl"), None);
    assert_eq!(store.get("perm"), Some(b"p".to_vec()));
}

#[test]
fn empty_batch_succeeds_and_changes_nothing() {
    let (mut store, clock) = seeded();
    let batch = Batch::new();
    assert!(batch.is_empty());
    store.apply(batch).unwrap();
    assert_seeded_unchanged(&store, &clock);
}

#[test]
fn puts_and_removes_take_effect() {
    let (mut store, _) = seeded();
    store
        .apply(batch(|b| {
            b.put("new", b"n".to_vec());
            b.remove("perm");
            b.put("ttl", b"replaced".to_vec());
        }))
        .unwrap();
    assert_eq!(store.get("new"), Some(b"n".to_vec()));
    assert_eq!(store.get("perm"), None);
    assert_eq!(store.get("ttl"), Some(b"replaced".to_vec()));
    assert_eq!(store.len(), 2);
}

#[test]
fn put_clears_existing_ttl() {
    let (mut store, clock) = seeded();
    store
        .apply(batch(|b| b.put("ttl", b"t2".to_vec())))
        .unwrap();
    clock.advance_millis(1_000);
    assert_eq!(store.get("ttl"), Some(b"t2".to_vec()));
}

#[test]
fn put_revives_expired_key() {
    let (mut store, _) = seeded();
    store
        .apply(batch(|b| b.put("expired", b"back".to_vec())))
        .unwrap();
    assert_eq!(store.get("expired"), Some(b"back".to_vec()));
}

#[test]
fn removing_a_ttl_key_before_expiry_succeeds() {
    let (mut store, _) = seeded();
    store.apply(batch(|b| b.remove("ttl"))).unwrap();
    assert_eq!(store.get("ttl"), None);
}

#[test]
fn later_changes_to_the_same_key_win() {
    let (mut store, _) = store();
    store
        .apply(batch(|b| {
            b.put("k", b"1".to_vec());
            b.put("k", b"2".to_vec());
            b.put("k", b"3".to_vec());
        }))
        .unwrap();
    assert_eq!(store.get("k"), Some(b"3".to_vec()));
}

#[test]
fn remove_may_target_a_key_put_earlier_in_the_batch() {
    let (mut store, _) = store();
    store
        .apply(batch(|b| {
            b.put("k", b"v".to_vec());
            b.remove("k");
        }))
        .unwrap();
    assert_eq!(store.get("k"), None);
    assert!(store.is_empty());
}

#[test]
fn put_after_remove_restores_the_key() {
    let (mut store, _) = seeded();
    store
        .apply(batch(|b| {
            b.remove("perm");
            b.put("perm", b"again".to_vec());
        }))
        .unwrap();
    assert_eq!(store.get("perm"), Some(b"again".to_vec()));
}

fn rejected(store: &mut Store<ManualClock>, batch: Batch) -> BatchError {
    store.apply(batch).expect_err("batch should be rejected")
}

#[test]
fn removing_a_missing_key_fails_and_names_it() {
    let (mut store, clock) = seeded();
    let err = rejected(
        &mut store,
        batch(|b| {
            b.put("new", b"n".to_vec());
            b.remove("perm");
            b.remove("ghost");
            b.put("perm", b"x".to_vec());
        }),
    );
    assert_eq!(err.key(), "ghost");
    assert_eq!(err.index(), 2);
    assert_seeded_unchanged(&store, &clock);
}

#[test]
fn removing_an_expired_key_fails() {
    let (mut store, clock) = seeded();
    let err = rejected(&mut store, batch(|b| b.remove("expired")));
    assert_eq!(err.key(), "expired");
    assert_seeded_unchanged(&store, &clock);
}

#[test]
fn removing_the_same_key_twice_fails_on_the_second() {
    let (mut store, clock) = seeded();
    let err = rejected(
        &mut store,
        batch(|b| {
            b.remove("perm");
            b.remove("perm");
        }),
    );
    assert_eq!(err.key(), "perm");
    assert_eq!(err.index(), 1);
    assert_seeded_unchanged(&store, &clock);
}

#[test]
fn removing_a_key_put_then_removed_fails() {
    let (mut store, clock) = seeded();
    let err = rejected(
        &mut store,
        batch(|b| {
            b.put("new", b"n".to_vec());
            b.remove("new");
            b.remove("new");
        }),
    );
    assert_eq!((err.key(), err.index()), ("new", 2));
    assert_seeded_unchanged(&store, &clock);
}

#[test]
fn remove_before_put_of_missing_key_fails() {
    let (mut store, clock) = seeded();
    let err = rejected(
        &mut store,
        batch(|b| {
            b.remove("new");
            b.put("new", b"n".to_vec());
        }),
    );
    assert_eq!((err.key(), err.index()), ("new", 0));
    assert_seeded_unchanged(&store, &clock);
}

#[test]
fn first_failing_remove_is_reported() {
    let (mut store, _) = store();
    let err = rejected(
        &mut store,
        batch(|b| {
            b.remove("a");
            b.remove("b");
        }),
    );
    assert_eq!((err.key(), err.index()), ("a", 0));
}

#[test]
fn key_expiring_at_apply_time_counts_as_missing() {
    let (mut store, clock) = seeded();
    clock.advance_millis(90); // "ttl" expires exactly now.
    let err = rejected(&mut store, batch(|b| b.remove("ttl")));
    assert_eq!(err.key(), "ttl");
    assert_eq!(store.get("perm"), Some(b"p".to_vec()));
}

#[test]
fn rejected_batch_is_returned_intact_and_can_be_retried() {
    let (mut store, _) = store();
    let original = batch(|b| {
        b.put("a", b"1".to_vec());
        b.remove("b");
    });
    let err = rejected(&mut store, original.clone());
    let returned = err.into_batch();
    assert_eq!(returned, original);

    store.set("b", b"now present".to_vec());
    store.apply(returned).unwrap();
    assert_eq!(store.get("a"), Some(b"1".to_vec()));
    assert_eq!(store.get("b"), None);
}

#[test]
fn keys_with_unusual_characters_are_reported_exactly() {
    let (mut store, _) = store();
    let key = "line\nbreak \"quoted\" 🔑";
    let err = rejected(&mut store, batch(|b| b.remove(key)));
    assert_eq!(err.key(), key);
    // Display escapes the key so it cannot break log lines.
    let shown = err.to_string();
    assert!(shown.contains(r#""line\nbreak \"quoted\" 🔑""#), "{shown}");
}

#[test]
fn error_debug_does_not_dump_values() {
    let (mut store, _) = store();
    let err = rejected(
        &mut store,
        batch(|b| {
            b.put("a", b"top-secret-value".to_vec());
            b.remove("missing");
        }),
    );
    let debug = format!("{err:?}");
    assert!(debug.contains("missing"), "{debug}");
    assert!(
        !debug.contains(&format!("{:?}", b"top-secret-value".to_vec())),
        "{debug}"
    );
}

#[test]
fn batch_len_counts_recorded_changes() {
    let b = batch(|b| {
        b.put("a", Vec::new());
        b.remove("a");
        b.remove("a");
    });
    assert_eq!(b.len(), 3);
    assert!(!b.is_empty());
}

#[test]
fn batch_and_error_are_thread_safe() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    fn assert_error<E: std::error::Error>() {}
    assert_send_sync::<Batch>();
    assert_send_sync::<BatchError>();
    assert_error::<BatchError>();
}
