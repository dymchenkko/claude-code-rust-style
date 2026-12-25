use std::time::Duration;

use kvlite::Store;
use kvlite::clock::{ManualClock, SystemClock};

fn store() -> (Store<ManualClock>, ManualClock) {
    let clock = ManualClock::new();
    (Store::new(clock.clone()), clock)
}

#[test]
fn new_store_is_empty() {
    let (store, _) = store();
    assert_eq!(store.len(), 0);
    assert!(store.is_empty());
    assert_eq!(store.get("missing"), None);
}

#[test]
fn set_then_get_returns_value() {
    let (mut store, _) = store();
    store.set("a", b"one");
    store.set(String::from("b"), vec![2, 3]);
    assert_eq!(store.get("a"), Some(b"one".to_vec()));
    assert_eq!(store.get("b"), Some(vec![2, 3]));
    assert_eq!(store.len(), 2);
}

#[test]
fn empty_key_and_value_are_stored() {
    let (mut store, _) = store();
    store.set("", Vec::new());
    assert_eq!(store.get(""), Some(Vec::new()));
    assert_eq!(store.len(), 1);
}

#[test]
fn set_without_ttl_never_expires() {
    let (mut store, clock) = store();
    store.set("k", b"v");
    clock.advance_millis(u64::MAX / 2);
    assert_eq!(store.get("k"), Some(b"v".to_vec()));
}

#[test]
fn ttl_value_is_live_until_deadline_then_expires() {
    let (mut store, clock) = store();
    clock.advance_millis(1_000);
    store.set_with_ttl("k", b"v", Duration::from_millis(100));

    clock.advance_millis(99);
    assert_eq!(store.get("k"), Some(b"v".to_vec()));
    assert_eq!(store.len(), 1);

    clock.advance_millis(1);
    assert_eq!(store.get("k"), None);
    assert_eq!(store.len(), 0);
    assert!(store.is_empty());
}

#[test]
fn zero_ttl_expires_immediately() {
    let (mut store, _) = store();
    store.set_with_ttl("k", b"v", Duration::ZERO);
    assert_eq!(store.get("k"), None);
    assert_eq!(store.len(), 0);
}

#[test]
fn huge_ttl_does_not_overflow() {
    let (mut store, clock) = store();
    clock.advance_millis(10);
    store.set_with_ttl("k", b"v", Duration::MAX);
    clock.advance_millis(u64::MAX / 2);
    assert_eq!(store.get("k"), Some(b"v".to_vec()));
}

#[test]
fn set_replaces_value_and_clears_ttl() {
    let (mut store, clock) = store();
    store.set_with_ttl("k", b"old", Duration::from_millis(10));
    store.set("k", b"new");
    clock.advance_millis(1_000);
    assert_eq!(store.get("k"), Some(b"new".to_vec()));
    assert_eq!(store.len(), 1);
}

#[test]
fn set_with_ttl_replaces_value_and_adds_ttl() {
    let (mut store, clock) = store();
    store.set("k", b"old");
    store.set_with_ttl("k", b"new", Duration::from_millis(10));
    assert_eq!(store.get("k"), Some(b"new".to_vec()));
    clock.advance_millis(10);
    assert_eq!(store.get("k"), None);
}

#[test]
fn resetting_ttl_measures_from_new_set_time() {
    let (mut store, clock) = store();
    store.set_with_ttl("k", b"v1", Duration::from_millis(100));
    clock.advance_millis(80);
    store.set_with_ttl("k", b"v2", Duration::from_millis(100));
    clock.advance_millis(50);
    assert_eq!(store.get("k"), Some(b"v2".to_vec()));
    clock.advance_millis(50);
    assert_eq!(store.get("k"), None);
}

#[test]
fn shorter_ttl_on_reset_takes_effect() {
    let (mut store, clock) = store();
    store.set_with_ttl("k", b"v", Duration::from_secs(60));
    store.set_with_ttl("k", b"v", Duration::from_millis(5));
    clock.advance_millis(5);
    assert_eq!(store.get("k"), None);
}

#[test]
fn setting_expired_key_revives_it() {
    let (mut store, clock) = store();
    store.set_with_ttl("k", b"v", Duration::from_millis(1));
    clock.advance_millis(1);
    store.set("k", b"again");
    assert_eq!(store.get("k"), Some(b"again".to_vec()));
    assert_eq!(store.len(), 1);
}

#[test]
fn delete_live_key_returns_true_and_removes_it() {
    let (mut store, _) = store();
    store.set("k", b"v");
    assert!(store.delete("k"));
    assert_eq!(store.get("k"), None);
    assert_eq!(store.len(), 0);
    assert!(!store.delete("k"));
}

#[test]
fn delete_missing_key_returns_false() {
    let (mut store, _) = store();
    store.set("other", b"v");
    assert!(!store.delete("missing"));
    assert_eq!(store.len(), 1);
}

#[test]
fn delete_expired_key_returns_false() {
    let (mut store, clock) = store();
    store.set_with_ttl("k", b"v", Duration::from_millis(10));
    clock.advance_millis(10);
    assert!(!store.delete("k"));
}

#[test]
fn len_counts_only_live_keys() {
    let (mut store, clock) = store();
    store.set("forever", b"1");
    store.set_with_ttl("short", b"2", Duration::from_millis(10));
    store.set_with_ttl("long", b"3", Duration::from_millis(20));
    assert_eq!(store.len(), 3);

    clock.advance_millis(10);
    assert_eq!(store.len(), 2);

    clock.advance_millis(10);
    assert_eq!(store.len(), 1);
    assert!(!store.is_empty());
}

#[test]
fn sub_millisecond_ttl_expires_immediately() {
    let (mut store, _) = store();
    store.set_with_ttl("k", b"v", Duration::from_micros(999));
    assert_eq!(store.get("k"), None);
}

#[test]
fn works_with_system_clock() {
    let mut store = Store::new(SystemClock);
    store.set_with_ttl("k", b"v", Duration::from_secs(3_600));
    assert_eq!(store.get("k"), Some(b"v".to_vec()));
    assert!(store.delete("k"));
}
