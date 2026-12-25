#[macro_use]
mod support;

use std::path::PathBuf;
use std::time::Duration;

use kvlite::clock::ManualClock;
use kvlite::{Batch, SharedStore, Store};

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("kvlite-hidden-{}-{name}", std::process::id()))
}

#[test]
fn set_get_delete_and_ttl() {
    let clock = ManualClock::new();
    let mut store = v!(Store::new(clock.clone()));
    let _ = store.set("a", b"1".to_vec());
    let _ = store.set_with_ttl("b", b"2".to_vec(), Duration::from_secs(10));
    assert_eq!(store.get("a"), Some(b"1".to_vec()));
    assert_eq!(store.len(), 2);
    clock.advance_millis(9_999);
    assert_eq!(store.get("b"), Some(b"2".to_vec()));
    clock.advance_millis(1);
    assert_eq!(store.get("b"), None);
    assert_eq!(store.len(), 1);
    assert!(!store.delete("b"));
    let key = String::from("a");
    assert!(store.delete(&key));
    assert_eq!(store.get("a"), None);
}

#[test]
fn resetting_a_key_replaces_its_expiry() {
    let clock = ManualClock::new();
    let mut store = v!(Store::new(clock.clone()));
    let _ = store.set_with_ttl("k", b"old".to_vec(), Duration::from_secs(1));
    let _ = store.set("k", b"new".to_vec());
    clock.advance_millis(5_000);
    assert_eq!(store.get("k"), Some(b"new".to_vec()));
}

#[test]
fn snapshot_round_trip_keeps_remaining_ttl() {
    let clock = ManualClock::new();
    let mut store = v!(Store::new(clock.clone()));
    let _ = store.set("plain", vec![0, 255, 10, 13, 0]);
    let _ = store.set("späce key\nwith newline", b"x".to_vec());
    let _ = store.set_with_ttl("soon", b"y".to_vec(), Duration::from_secs(10));
    let _ = store.set_with_ttl("gone", b"z".to_vec(), Duration::from_secs(1));
    clock.advance_millis(4_000);
    let path = temp_path("roundtrip");
    let _ = v!(store.save(&path));

    let later = ManualClock::new();
    later.advance_millis(1_000_000);
    let loaded = v!(Store::load(&path, later.clone()));
    assert_eq!(loaded.get("plain"), Some(vec![0, 255, 10, 13, 0]));
    assert_eq!(loaded.get("späce key\nwith newline"), Some(b"x".to_vec()));
    assert_eq!(loaded.get("gone"), None);
    assert_eq!(loaded.len(), 3);
    later.advance_millis(5_999);
    assert_eq!(loaded.get("soon"), Some(b"y".to_vec()));
    later.advance_millis(1);
    assert_eq!(loaded.get("soon"), None);
}

#[test]
fn snapshot_failures_are_reported() {
    assert!(failed!(Store::load(&temp_path("does-not-exist"), ManualClock::new())));
    let corrupt = temp_path("corrupt");
    std::fs::write(&corrupt, b"definitely not a snapshot").expect("write");
    assert!(failed!(Store::load(&corrupt, ManualClock::new())));

    let clock = ManualClock::new();
    let mut store = v!(Store::new(clock.clone()));
    let _ = store.set("key", vec![7; 100]);
    let good = temp_path("truncate");
    let _ = v!(store.save(&good));
    let bytes = std::fs::read(&good).expect("read");
    std::fs::write(&good, &bytes[..bytes.len() - 10]).expect("truncate");
    assert!(failed!(Store::load(&good, ManualClock::new())));
}

#[test]
fn batches_are_atomic() {
    let mut store = v!(Store::new(ManualClock::new()));
    let _ = store.set("a", b"1".to_vec());
    let mut ok = v!(Batch::new());
    let _ = ok.put("b", b"2".to_vec());
    let _ = ok.remove("a");
    let _ = ok.put("a", b"3".to_vec());
    assert!(!failed!(store.apply(ok)));
    assert_eq!(store.get("a"), Some(b"3".to_vec()));
    assert_eq!(store.get("b"), Some(b"2".to_vec()));

    let mut bad = v!(Batch::new());
    let _ = bad.put("c", b"4".to_vec());
    let _ = bad.remove("missing");
    assert!(failed!(store.apply(bad)));
    assert_eq!(store.get("c"), None);
    assert_eq!(store.len(), 2);
}

#[test]
fn shared_store_across_threads() {
    let shared = v!(SharedStore::new(v!(Store::new(ManualClock::new()))));
    let _ = shared.set("hot", b"v".to_vec());
    let shared = &shared;
    std::thread::scope(|s| {
        for t in 0..4 {
            s.spawn(move || {
                for i in 0..50 {
                    assert_eq!(shared.get("hot"), Some(b"v".to_vec()));
                    assert_eq!(shared.get("cold"), None);
                    let _ = shared.set(&format!("k-{t}-{i}"), vec![1]);
                }
            });
        }
    });
    assert_eq!(shared.hits(), 200);
    assert_eq!(shared.misses(), 200);
    let mut batch = v!(Batch::new());
    let _ = batch.remove("k-0-0");
    assert!(!failed!(shared.apply(batch)));
    assert_eq!(shared.get("k-0-0"), None);
}
