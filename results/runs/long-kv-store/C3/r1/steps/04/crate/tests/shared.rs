use std::thread;
use std::time::Duration;

use kvlite::clock::{ManualClock, SystemClock};
use kvlite::{Batch, SharedStore, Store};

fn shared() -> (SharedStore<ManualClock>, ManualClock) {
    let clock = ManualClock::new();
    (SharedStore::new(Store::new(clock.clone())), clock)
}

#[test]
fn wraps_existing_contents_and_ttls() {
    let clock = ManualClock::new();
    let mut store = Store::new(clock.clone());
    store.set("a", b"1".to_vec());
    store.set_with_ttl("t", b"2".to_vec(), Duration::from_millis(10));
    let shared = SharedStore::from(store);

    assert_eq!(shared.get("a"), Some(b"1".to_vec()));
    assert_eq!(shared.get("t"), Some(b"2".to_vec()));
    clock.advance_millis(10);
    assert_eq!(shared.get("t"), None);
}

#[test]
fn set_and_get() {
    let (shared, _) = shared();
    shared.set("k", b"v".to_vec());
    assert_eq!(shared.get("k"), Some(b"v".to_vec()));
    shared.set(String::from("k"), b"w".to_vec());
    assert_eq!(shared.get("k"), Some(b"w".to_vec()));
}

#[test]
fn set_clears_ttl() {
    let clock = ManualClock::new();
    let mut store = Store::new(clock.clone());
    store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
    let shared = SharedStore::new(store);
    shared.set("k", b"new".to_vec());
    clock.advance_millis(100);
    assert_eq!(shared.get("k"), Some(b"new".to_vec()));
}

#[test]
fn counters_start_at_zero_and_track_gets() {
    let (shared, clock) = shared();
    assert_eq!((shared.hits(), shared.misses()), (0, 0));

    let mut store = Store::new(clock.clone());
    store.set_with_ttl("t", b"x".to_vec(), Duration::from_millis(5));
    let shared_ttl = SharedStore::new(store);

    shared.set("k", b"v".to_vec());
    let _ = shared.get("k");
    let _ = shared.get("k");
    let _ = shared.get("missing");
    assert_eq!((shared.hits(), shared.misses()), (2, 1));

    // An expired value counts as a miss.
    let _ = shared_ttl.get("t");
    clock.advance_millis(5);
    let _ = shared_ttl.get("t");
    assert_eq!((shared_ttl.hits(), shared_ttl.misses()), (1, 1));
}

#[test]
fn only_get_affects_counters() {
    let (shared, _) = shared();
    shared.set("k", b"v".to_vec());
    let mut batch = Batch::new();
    batch.put("a", b"1".to_vec());
    batch.remove("k");
    shared.apply(batch).unwrap();
    let mut bad = Batch::new();
    bad.remove("nope");
    shared.apply(bad).unwrap_err();
    assert_eq!((shared.hits(), shared.misses()), (0, 0));
}

#[test]
fn apply_success_and_failure() {
    let (shared, _) = shared();
    shared.set("old", b"x".to_vec());

    let mut batch = Batch::new();
    batch.put("new", b"y".to_vec());
    batch.remove("old");
    shared.apply(batch).unwrap();
    assert_eq!(shared.get("old"), None);
    assert_eq!(shared.get("new"), Some(b"y".to_vec()));

    let mut bad = Batch::new();
    bad.put("new", b"changed".to_vec());
    bad.remove("old");
    let err = shared.apply(bad).unwrap_err();
    assert_eq!(err.key(), "old");
    assert_eq!(shared.get("new"), Some(b"y".to_vec()), "failed batch must not apply");
}

#[test]
fn clones_share_store_and_counters() {
    let (shared, _) = shared();
    let other = shared.clone();
    other.set("k", b"v".to_vec());
    assert_eq!(shared.get("k"), Some(b"v".to_vec()));
    let _ = other.get("missing");
    assert_eq!((shared.hits(), shared.misses()), (1, 1));
    assert_eq!((other.hits(), other.misses()), (1, 1));
}

#[test]
fn concurrent_gets_are_all_counted() {
    const THREADS: u64 = 8;
    const GETS: u64 = 2_000;
    let shared = SharedStore::new(Store::new(SystemClock));
    shared.set("present", b"v".to_vec());

    thread::scope(|s| {
        for _ in 0..THREADS {
            let shared = shared.clone();
            s.spawn(move || {
                for i in 0..GETS {
                    let key = if i % 4 == 0 { "absent" } else { "present" };
                    let _ = shared.get(key);
                }
            });
        }
    });

    assert_eq!(shared.misses(), THREADS * GETS / 4);
    assert_eq!(shared.hits(), THREADS * GETS * 3 / 4);
}

#[test]
fn concurrent_writers_lose_no_updates() {
    const THREADS: usize = 8;
    const KEYS: usize = 200;
    let shared = SharedStore::new(Store::new(SystemClock));

    thread::scope(|s| {
        for t in 0..THREADS {
            let shared = shared.clone();
            s.spawn(move || {
                for i in 0..KEYS {
                    if i % 2 == 0 {
                        shared.set(format!("{t}/{i}"), vec![u8::try_from(t).unwrap()]);
                    } else {
                        let mut batch = Batch::new();
                        batch.put(format!("{t}/{i}"), vec![u8::try_from(t).unwrap()]);
                        shared.apply(batch).unwrap();
                    }
                }
            });
        }
    });

    for t in 0..THREADS {
        for i in 0..KEYS {
            assert_eq!(shared.get(&format!("{t}/{i}")), Some(vec![u8::try_from(t).unwrap()]));
        }
    }
}

#[test]
fn readers_never_see_half_applied_batch() {
    // Each batch moves a token by first putting it in the new slot and then
    // removing it from the old one. Were a half-applied batch visible, both
    // slots would be live at once, and a "remove both" batch would succeed.
    const ROUNDS: usize = 5_000;
    let shared = SharedStore::new(Store::new(SystemClock));
    shared.set("left", b"token".to_vec());

    thread::scope(|s| {
        let writer = shared.clone();
        s.spawn(move || {
            for i in 0..ROUNDS {
                let (from, to) = if i % 2 == 0 { ("left", "right") } else { ("right", "left") };
                let mut batch = Batch::new();
                batch.put(to, b"token".to_vec());
                batch.remove(from);
                writer.apply(batch).unwrap();
            }
        });
        for _ in 0..4 {
            let reader = shared.clone();
            s.spawn(move || {
                for _ in 0..ROUNDS {
                    let mut both = Batch::new();
                    both.remove("left");
                    both.remove("right");
                    assert!(reader.apply(both).is_err(), "both slots were live at once");
                }
            });
        }
    });

    let left = shared.get("left").is_some();
    let right = shared.get("right").is_some();
    assert!(left ^ right, "exactly one slot must hold the token");
}

#[test]
fn debug_shows_counters_not_values() {
    let (shared, _) = shared();
    shared.set("k", b"super-secret".to_vec());
    let _ = shared.get("k");
    let rendered = format!("{shared:?}");
    assert!(rendered.contains("SharedStore") && rendered.contains("hits: 1"), "{rendered}");
    assert!(!rendered.contains("super-secret"));
}

#[test]
fn is_send_sync() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<SharedStore<SystemClock>>();
    assert_send_sync::<SharedStore<ManualClock>>();
}
