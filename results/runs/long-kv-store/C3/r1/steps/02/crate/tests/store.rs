use std::time::Duration;

use kvlite::Store;
use kvlite::clock::{ManualClock, SystemClock};

fn store() -> (Store<ManualClock>, ManualClock) {
    let clock = ManualClock::new();
    (Store::new(clock.clone()), clock)
}

#[test]
fn get_missing_key_is_none() {
    let (store, _) = store();
    assert_eq!(store.get("nope"), None);
    assert_eq!(store.len(), 0);
    assert!(store.is_empty());
}

#[test]
fn set_then_get_round_trips() {
    let (mut store, _) = store();
    store.set("a", vec![1, 2, 3]);
    store.set(String::from("empty"), Vec::new());
    assert_eq!(store.get("a"), Some(vec![1, 2, 3]));
    assert_eq!(store.get("empty"), Some(Vec::new()));
    assert_eq!(store.len(), 2);
}

#[test]
fn set_without_ttl_never_expires() {
    let (mut store, clock) = store();
    store.set("k", b"v".to_vec());
    clock.advance_millis(u64::MAX / 2);
    assert_eq!(store.get("k"), Some(b"v".to_vec()));
}

#[test]
fn ttl_value_live_until_exactly_ttl_elapsed() {
    let (mut store, clock) = store();
    clock.advance_millis(1_000);
    store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(500));

    clock.advance_millis(499);
    assert_eq!(store.get("k"), Some(b"v".to_vec()));
    assert_eq!(store.len(), 1);

    clock.advance_millis(1);
    assert_eq!(store.get("k"), None);
    assert_eq!(store.len(), 0);
    assert!(store.is_empty());
}

#[test]
fn zero_ttl_is_immediately_expired() {
    let (mut store, _) = store();
    store.set_with_ttl("k", b"v".to_vec(), Duration::ZERO);
    assert_eq!(store.get("k"), None);
    assert_eq!(store.len(), 0);
}

#[test]
fn sub_millisecond_ttl_rounds_up() {
    let (mut store, clock) = store();
    store.set_with_ttl("k", b"v".to_vec(), Duration::from_micros(1));
    assert_eq!(store.get("k"), Some(b"v".to_vec()));
    clock.advance_millis(1);
    assert_eq!(store.get("k"), None);
}

#[test]
fn huge_ttl_does_not_overflow() {
    let (mut store, clock) = store();
    clock.advance_millis(10);
    store.set_with_ttl("k", b"v".to_vec(), Duration::MAX);
    clock.advance_millis(u64::MAX / 2);
    assert_eq!(store.get("k"), Some(b"v".to_vec()));
}

#[test]
fn set_replaces_value_and_clears_ttl() {
    let (mut store, clock) = store();
    store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
    store.set("k", b"new".to_vec());
    clock.advance_millis(100);
    assert_eq!(store.get("k"), Some(b"new".to_vec()));
    assert_eq!(store.len(), 1);
}

#[test]
fn set_with_ttl_replaces_value_and_adds_ttl() {
    let (mut store, clock) = store();
    store.set("k", b"old".to_vec());
    store.set_with_ttl("k", b"new".to_vec(), Duration::from_millis(10));
    assert_eq!(store.get("k"), Some(b"new".to_vec()));
    clock.advance_millis(10);
    assert_eq!(store.get("k"), None);
}

#[test]
fn resetting_ttl_measures_from_new_set_time() {
    let (mut store, clock) = store();
    store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(100));
    clock.advance_millis(80);
    store.set_with_ttl("k", b"v2".to_vec(), Duration::from_millis(100));
    clock.advance_millis(80);
    assert_eq!(store.get("k"), Some(b"v2".to_vec()));
    clock.advance_millis(20);
    assert_eq!(store.get("k"), None);
}

#[test]
fn resetting_expired_key_revives_it() {
    let (mut store, clock) = store();
    store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(1));
    clock.advance_millis(5);
    assert_eq!(store.get("k"), None);
    store.set("k", b"back".to_vec());
    assert_eq!(store.get("k"), Some(b"back".to_vec()));
    assert_eq!(store.len(), 1);
}

#[test]
fn delete_reports_live_removal() {
    let (mut store, _) = store();
    store.set("k", b"v".to_vec());
    assert!(store.delete("k"));
    assert_eq!(store.get("k"), None);
    assert!(!store.delete("k"));
    assert!(!store.delete("never-set"));
}

#[test]
fn delete_expired_key_returns_false() {
    let (mut store, clock) = store();
    store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
    clock.advance_millis(10);
    assert!(!store.delete("k"));
    assert_eq!(store.len(), 0);
}

#[test]
fn len_counts_only_live_keys() {
    let (mut store, clock) = store();
    store.set("forever", b"1".to_vec());
    store.set_with_ttl("short", b"2".to_vec(), Duration::from_millis(10));
    store.set_with_ttl("long", b"3".to_vec(), Duration::from_millis(100));
    assert_eq!(store.len(), 3);

    clock.advance_millis(10);
    assert_eq!(store.len(), 2);

    clock.advance_millis(90);
    assert_eq!(store.len(), 1);
    assert!(!store.is_empty());

    store.delete("forever");
    assert!(store.is_empty());
}

#[test]
fn keys_are_independent() {
    let (mut store, _) = store();
    store.set("a", b"1".to_vec());
    store.set("b", b"2".to_vec());
    assert!(store.delete("a"));
    assert_eq!(store.get("b"), Some(b"2".to_vec()));
}

#[test]
fn works_with_system_clock() {
    let mut store = Store::new(SystemClock);
    store.set("k", b"v".to_vec());
    store.set_with_ttl("t", b"v".to_vec(), Duration::from_secs(3600));
    assert_eq!(store.get("k"), Some(b"v".to_vec()));
    assert_eq!(store.get("t"), Some(b"v".to_vec()));
}

#[test]
fn debug_does_not_leak_values() {
    let (mut store, _) = store();
    store.set("k", b"super-secret-value".to_vec());
    let rendered = format!("{store:?}");
    assert!(rendered.contains("Store"));
    assert!(!rendered.contains("super-secret"));
    assert!(!rendered.contains("115")); // first byte of the value, as a number
}

#[test]
fn store_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Store<SystemClock>>();
    assert_send_sync::<Store<ManualClock>>();
}
