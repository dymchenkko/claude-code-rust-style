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
    assert_eq!(store.get("a"), Some(vec![1, 2, 3]));
    assert_eq!(store.len(), 1);
    assert!(!store.is_empty());
}

#[test]
fn empty_key_and_value_are_storable() {
    let (mut store, _) = store();
    store.set("", Vec::new());
    assert_eq!(store.get(""), Some(Vec::new()));
}

#[test]
fn set_without_ttl_never_expires() {
    let (mut store, clock) = store();
    store.set("a", b"x".to_vec());
    clock.advance_millis(u64::MAX / 2);
    assert_eq!(store.get("a"), Some(b"x".to_vec()));
}

#[test]
fn ttl_value_is_live_until_deadline_then_expires() {
    let (mut store, clock) = store();
    clock.advance_millis(1_000);
    store.set_with_ttl("a", b"x".to_vec(), Duration::from_millis(100));

    clock.advance_millis(99);
    assert_eq!(store.get("a"), Some(b"x".to_vec()));
    assert_eq!(store.len(), 1);

    clock.advance_millis(1);
    assert_eq!(store.get("a"), None);
    assert_eq!(store.len(), 0);
    assert!(store.is_empty());
}

#[test]
fn zero_ttl_is_immediately_expired() {
    let (mut store, _) = store();
    store.set_with_ttl("a", b"x".to_vec(), Duration::ZERO);
    assert_eq!(store.get("a"), None);
    assert_eq!(store.len(), 0);
}

#[test]
fn sub_millisecond_ttl_never_expires_early() {
    let (mut store, clock) = store();
    store.set_with_ttl("a", b"x".to_vec(), Duration::from_micros(1_500));
    clock.advance_millis(1);
    assert_eq!(store.get("a"), Some(b"x".to_vec()));
    clock.advance_millis(1);
    assert_eq!(store.get("a"), None);
}

#[test]
fn huge_ttl_saturates_instead_of_overflowing() {
    let (mut store, clock) = store();
    clock.advance_millis(10);
    store.set_with_ttl("a", b"x".to_vec(), Duration::MAX);
    clock.advance_millis(u64::MAX / 2);
    assert_eq!(store.get("a"), Some(b"x".to_vec()));
}

#[test]
fn overwrite_replaces_value() {
    let (mut store, _) = store();
    store.set("a", b"old".to_vec());
    store.set("a", b"new".to_vec());
    assert_eq!(store.get("a"), Some(b"new".to_vec()));
    assert_eq!(store.len(), 1);
}

#[test]
fn plain_set_clears_previous_ttl() {
    let (mut store, clock) = store();
    store.set_with_ttl("a", b"old".to_vec(), Duration::from_millis(10));
    store.set("a", b"new".to_vec());
    clock.advance_millis(1_000);
    assert_eq!(store.get("a"), Some(b"new".to_vec()));
}

#[test]
fn ttl_set_adds_expiry_to_permanent_key() {
    let (mut store, clock) = store();
    store.set("a", b"old".to_vec());
    store.set_with_ttl("a", b"new".to_vec(), Duration::from_millis(10));
    assert_eq!(store.get("a"), Some(b"new".to_vec()));
    clock.advance_millis(10);
    assert_eq!(store.get("a"), None);
}

#[test]
fn resetting_ttl_measures_from_the_new_write() {
    let (mut store, clock) = store();
    store.set_with_ttl("a", b"x".to_vec(), Duration::from_millis(10));
    clock.advance_millis(8);
    store.set_with_ttl("a", b"y".to_vec(), Duration::from_millis(10));
    clock.advance_millis(8);
    assert_eq!(store.get("a"), Some(b"y".to_vec()));
    clock.advance_millis(2);
    assert_eq!(store.get("a"), None);
}

#[test]
fn shorter_ttl_on_overwrite_takes_effect() {
    let (mut store, clock) = store();
    store.set_with_ttl("a", b"x".to_vec(), Duration::from_secs(60));
    store.set_with_ttl("a", b"y".to_vec(), Duration::from_millis(5));
    clock.advance_millis(5);
    assert_eq!(store.get("a"), None);
}

#[test]
fn setting_an_expired_key_revives_it() {
    let (mut store, clock) = store();
    store.set_with_ttl("a", b"x".to_vec(), Duration::from_millis(5));
    clock.advance_millis(5);
    assert_eq!(store.get("a"), None);
    store.set("a", b"y".to_vec());
    assert_eq!(store.get("a"), Some(b"y".to_vec()));
    assert_eq!(store.len(), 1);
}

#[test]
fn delete_live_key_returns_true_and_removes_it() {
    let (mut store, _) = store();
    store.set("a", b"x".to_vec());
    assert!(store.delete("a"));
    assert_eq!(store.get("a"), None);
    assert_eq!(store.len(), 0);
}

#[test]
fn delete_missing_key_returns_false() {
    let (mut store, _) = store();
    assert!(!store.delete("a"));
}

#[test]
fn delete_twice_returns_false_the_second_time() {
    let (mut store, _) = store();
    store.set("a", b"x".to_vec());
    assert!(store.delete("a"));
    assert!(!store.delete("a"));
}

#[test]
fn delete_expired_key_returns_false() {
    let (mut store, clock) = store();
    store.set_with_ttl("a", b"x".to_vec(), Duration::from_millis(5));
    clock.advance_millis(5);
    assert!(!store.delete("a"));
}

#[test]
fn delete_ttl_key_before_expiry_returns_true() {
    let (mut store, clock) = store();
    store.set_with_ttl("a", b"x".to_vec(), Duration::from_millis(5));
    clock.advance_millis(4);
    assert!(store.delete("a"));
    assert_eq!(store.get("a"), None);
}

#[test]
fn len_counts_only_live_keys_as_they_expire() {
    let (mut store, clock) = store();
    store.set("forever", b"0".to_vec());
    store.set_with_ttl("short", b"1".to_vec(), Duration::from_millis(10));
    store.set_with_ttl("long", b"2".to_vec(), Duration::from_millis(20));
    assert_eq!(store.len(), 3);

    clock.advance_millis(10);
    assert_eq!(store.len(), 2);

    clock.advance_millis(10);
    assert_eq!(store.len(), 1);
    assert!(!store.is_empty());

    assert!(store.delete("forever"));
    assert_eq!(store.len(), 0);
    assert!(store.is_empty());
}

#[test]
fn keys_are_independent() {
    let (mut store, clock) = store();
    store.set_with_ttl("a", b"1".to_vec(), Duration::from_millis(5));
    store.set("b", b"2".to_vec());
    clock.advance_millis(5);
    assert_eq!(store.get("a"), None);
    assert_eq!(store.get("b"), Some(b"2".to_vec()));
}

#[test]
fn accepts_owned_and_borrowed_inputs() {
    let (mut store, _) = store();
    store.set(String::from("owned"), vec![1]);
    store.set("borrowed", &b"bytes"[..]);
    assert_eq!(store.get("owned"), Some(vec![1]));
    assert_eq!(store.get("borrowed"), Some(b"bytes".to_vec()));
}

#[test]
fn works_with_system_clock() {
    let mut store = Store::new(SystemClock);
    store.set("a", b"x".to_vec());
    store.set_with_ttl("b", b"y".to_vec(), Duration::from_secs(3_600));
    assert_eq!(store.get("a"), Some(b"x".to_vec()));
    assert_eq!(store.get("b"), Some(b"y".to_vec()));
    assert_eq!(store.len(), 2);
}

#[test]
fn store_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Store<SystemClock>>();
    assert_send_sync::<Store<ManualClock>>();
}
