use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

use kvlite::clock::{ManualClock, SystemClock};
use kvlite::{Batch, SharedStore, Store};

fn shared() -> (SharedStore<ManualClock>, ManualClock) {
    let clock = ManualClock::new();
    (SharedStore::new(Store::new(clock.clone())), clock)
}

#[test]
fn is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<SharedStore<SystemClock>>();
    assert_send_sync::<SharedStore<ManualClock>>();
}

#[test]
fn set_then_get() {
    let (store, _) = shared();
    store.set("k", b"v".to_vec());
    assert_eq!(store.get("k"), Some(b"v".to_vec()));
    store.set(String::from("k"), b"w");
    assert_eq!(store.get("k"), Some(b"w".to_vec()));
}

#[test]
fn keeps_contents_and_expiry_of_wrapped_store() {
    let clock = ManualClock::new();
    let mut inner = Store::new(clock.clone());
    inner.set("forever", b"1");
    inner.set_with_ttl("brief", b"2", Duration::from_millis(50));
    let store = SharedStore::new(inner);

    assert_eq!(store.get("brief"), Some(b"2".to_vec()));
    clock.advance_millis(50);
    assert_eq!(store.get("brief"), None);
    assert_eq!(store.get("forever"), Some(b"1".to_vec()));
}

#[test]
fn set_clears_ttl() {
    let clock = ManualClock::new();
    let mut inner = Store::new(clock.clone());
    inner.set_with_ttl("k", b"old", Duration::from_millis(10));
    let store = SharedStore::new(inner);
    store.set("k", b"new".to_vec());
    clock.advance_millis(1_000);
    assert_eq!(store.get("k"), Some(b"new".to_vec()));
}

#[test]
fn apply_success_and_failure() {
    let (store, _) = shared();
    store.set("a", b"1".to_vec());

    let mut ok = Batch::new();
    ok.remove("a");
    ok.put("b", b"2".to_vec());
    store.apply(ok).unwrap();
    assert_eq!(store.get("a"), None);
    assert_eq!(store.get("b"), Some(b"2".to_vec()));

    let mut bad = Batch::new();
    bad.put("c", b"3".to_vec());
    bad.remove("b");
    bad.remove("a");
    let err = store.apply(bad).unwrap_err();
    assert_eq!((err.key(), err.index()), ("a", 2));
    assert_eq!(store.get("b"), Some(b"2".to_vec()));
    assert_eq!(store.get("c"), None);
}

#[test]
fn counters_start_at_zero() {
    let (store, _) = shared();
    assert_eq!((store.hits(), store.misses()), (0, 0));
}

#[test]
fn counts_hits_and_misses_including_expired() {
    let clock = ManualClock::new();
    let mut inner = Store::new(clock.clone());
    inner.set_with_ttl("ttl", b"t", Duration::from_millis(10));
    let store = SharedStore::new(inner);
    store.set("k", b"v".to_vec());

    let _ = store.get("k");
    let _ = store.get("k");
    let _ = store.get("ttl");
    let _ = store.get("missing");
    assert_eq!((store.hits(), store.misses()), (3, 1));

    clock.advance_millis(10);
    let _ = store.get("ttl");
    assert_eq!((store.hits(), store.misses()), (3, 2));
}

#[test]
fn only_get_affects_counters() {
    let (store, _) = shared();
    store.set("k", b"v".to_vec());
    let mut batch = Batch::new();
    batch.remove("k");
    store.apply(batch).unwrap();
    let mut failing = Batch::new();
    failing.remove("k");
    let _ = store.apply(failing);
    assert_eq!((store.hits(), store.misses()), (0, 0));
}

#[test]
fn empty_value_is_a_hit() {
    let (store, _) = shared();
    store.set("k", Vec::new());
    assert_eq!(store.get("k"), Some(Vec::new()));
    assert_eq!((store.hits(), store.misses()), (1, 0));
}

#[test]
fn clones_share_data_and_counters() {
    let (store, _) = shared();
    let other = store.clone();
    other.set("k", b"v".to_vec());
    assert_eq!(store.get("k"), Some(b"v".to_vec()));
    assert_eq!(other.get("nope"), None);
    assert_eq!((store.hits(), store.misses()), (1, 1));
    assert_eq!((other.hits(), other.misses()), (1, 1));
}

#[test]
fn concurrent_writers_and_readers_lose_nothing() {
    const THREADS: usize = 8;
    const KEYS: usize = 500;
    let (store, _) = shared();
    let start = Arc::new(Barrier::new(THREADS));

    let handles: Vec<_> = (0..THREADS)
        .map(|t| {
            let store = store.clone();
            let start = Arc::clone(&start);
            thread::spawn(move || {
                start.wait();
                for i in 0..KEYS {
                    let key = format!("{t}:{i}");
                    assert_eq!(store.get(&key), None);
                    store.set(key.clone(), i.to_le_bytes().to_vec());
                    assert_eq!(store.get(&key), Some(i.to_le_bytes().to_vec()));
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }

    for t in 0..THREADS {
        for i in 0..KEYS {
            assert_eq!(
                store.get(&format!("{t}:{i}")),
                Some(i.to_le_bytes().to_vec())
            );
        }
    }
    let total = (THREADS * KEYS) as u64;
    assert_eq!(store.misses(), total);
    assert_eq!(store.hits(), 2 * total);
}

/// A writer applies batches that update `a` then `b` to the same version. If a reader
/// could see a half-applied batch, it would read a newer `a` than the `b` read after it.
#[test]
fn readers_never_observe_half_applied_batch() {
    const VERSIONS: u64 = 2_000;
    const READERS: usize = 4;
    let (store, _) = shared();
    store.set("a", 0u64.to_le_bytes().to_vec());
    store.set("b", 0u64.to_le_bytes().to_vec());

    let read = |store: &SharedStore<ManualClock>, key: &str| {
        u64::from_le_bytes(store.get(key).unwrap().try_into().unwrap())
    };

    let writer = {
        let store = store.clone();
        thread::spawn(move || {
            for v in 1..=VERSIONS {
                let mut batch = Batch::new();
                batch.put("a", v.to_le_bytes().to_vec());
                batch.put("b", v.to_le_bytes().to_vec());
                store.apply(batch).unwrap();
            }
        })
    };
    let readers: Vec<_> = (0..READERS)
        .map(|_| {
            let store = store.clone();
            thread::spawn(move || {
                let mut last_a = 0;
                while last_a < VERSIONS {
                    let a = read(&store, "a");
                    let b = read(&store, "b");
                    assert!(b >= a, "saw a={a} but then b={b}");
                    assert!(a >= last_a, "a went backwards from {last_a} to {a}");
                    last_a = a;
                }
            })
        })
        .collect();

    writer.join().unwrap();
    for r in readers {
        r.join().unwrap();
    }
}

#[test]
fn concurrent_failing_batches_leave_store_unchanged() {
    const THREADS: usize = 8;
    let (store, _) = shared();
    store.set("keep", b"v".to_vec());

    let handles: Vec<_> = (0..THREADS)
        .map(|t| {
            let store = store.clone();
            thread::spawn(move || {
                for i in 0..200 {
                    let mut batch = Batch::new();
                    batch.put(format!("junk:{t}:{i}"), b"x".to_vec());
                    batch.remove("keep");
                    batch.remove("keep");
                    assert_eq!(store.apply(batch).unwrap_err().index(), 2);
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(store.get("keep"), Some(b"v".to_vec()));
    assert_eq!(store.get("junk:0:0"), None);
}
