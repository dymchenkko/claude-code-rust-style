use std::panic;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

use kvlite::clock::{Clock, ManualClock, SystemClock};
use kvlite::{Batch, SharedStore, Store};

fn shared() -> (SharedStore<ManualClock>, ManualClock) {
    let clock = ManualClock::new();
    (SharedStore::new(Store::new(clock.clone())), clock)
}

#[test]
fn starts_with_contents_of_wrapped_store() {
    let mut store = Store::new(ManualClock::new());
    store.set("a", b"1".to_vec());
    let shared = SharedStore::new(store);
    assert_eq!(shared.get("a"), Some(b"1".to_vec()));
    assert_eq!((shared.hits(), shared.misses()), (1, 0));
}

#[test]
fn set_then_get_round_trips_and_replaces() {
    let (shared, _) = shared();
    shared.set("k", b"old".to_vec());
    shared.set(String::from("k"), &b"new"[..]);
    assert_eq!(shared.get("k"), Some(b"new".to_vec()));
}

#[test]
fn set_clears_ttl_from_wrapped_store() {
    let clock = ManualClock::new();
    let mut store = Store::new(clock.clone());
    store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
    let shared = SharedStore::new(store);
    shared.set("k", b"new".to_vec());
    clock.advance_millis(1_000);
    assert_eq!(shared.get("k"), Some(b"new".to_vec()));
}

#[test]
fn counters_start_at_zero_and_track_gets() {
    let (shared, _) = shared();
    assert_eq!((shared.hits(), shared.misses()), (0, 0));
    shared.set("present", b"x".to_vec());
    assert_eq!((shared.hits(), shared.misses()), (0, 0), "set is not a get");

    assert!(shared.get("present").is_some());
    assert!(shared.get("present").is_some());
    assert!(shared.get("absent").is_none());
    assert_eq!((shared.hits(), shared.misses()), (2, 1));
}

#[test]
fn expired_value_counts_as_miss() {
    let clock = ManualClock::new();
    let mut store = Store::new(clock.clone());
    store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
    let shared = SharedStore::new(store);

    assert_eq!(shared.get("k"), Some(b"v".to_vec()));
    clock.advance_millis(10);
    assert_eq!(shared.get("k"), None);
    assert_eq!((shared.hits(), shared.misses()), (1, 1));
}

#[test]
fn empty_value_counts_as_hit() {
    let (shared, _) = shared();
    shared.set("k", Vec::new());
    assert_eq!(shared.get("k"), Some(Vec::new()));
    assert_eq!((shared.hits(), shared.misses()), (1, 0));
}

#[test]
fn apply_success_takes_effect() {
    let (shared, _) = shared();
    shared.set("old", b"1".to_vec());
    let mut batch = Batch::new();
    batch.put("new", b"2".to_vec());
    batch.remove("old");
    shared.apply(batch).unwrap();
    assert_eq!(shared.get("new"), Some(b"2".to_vec()));
    assert_eq!(shared.get("old"), None);
}

#[test]
fn apply_failure_reports_key_and_changes_nothing() {
    let (shared, _) = shared();
    shared.set("keep", b"1".to_vec());
    let mut batch = Batch::new();
    batch.put("keep", b"overwritten".to_vec());
    batch.put("new", b"2".to_vec());
    batch.remove("ghost");

    let err = shared.apply(batch).unwrap_err();
    assert_eq!(err.key(), "ghost");
    assert_eq!(shared.get("keep"), Some(b"1".to_vec()));
    assert_eq!(shared.get("new"), None);
}

#[test]
fn clones_share_data_and_counters() {
    let (a, _) = shared();
    let b = a.clone();
    a.set("k", b"v".to_vec());
    assert_eq!(b.get("k"), Some(b"v".to_vec()));
    assert!(a.get("missing").is_none());
    assert_eq!((a.hits(), a.misses()), (1, 1));
    assert_eq!((b.hits(), b.misses()), (1, 1));
}

#[test]
fn concurrent_gets_are_all_counted() {
    const THREADS: u64 = 8;
    const ROUNDS: u64 = 2_000;
    let (shared, _) = shared();
    shared.set("present", b"x".to_vec());

    thread::scope(|s| {
        for _ in 0..THREADS {
            s.spawn(|| {
                for _ in 0..ROUNDS {
                    assert_eq!(shared.get("present"), Some(b"x".to_vec()));
                    assert_eq!(shared.get("absent"), None);
                }
            });
        }
    });
    assert_eq!(shared.hits(), THREADS * ROUNDS);
    assert_eq!(shared.misses(), THREADS * ROUNDS);
}

#[test]
fn concurrent_writers_do_not_lose_updates() {
    const THREADS: usize = 8;
    const KEYS: usize = 500;
    let (shared, _) = shared();

    thread::scope(|s| {
        for t in 0..THREADS {
            let shared = &shared;
            s.spawn(move || {
                for k in 0..KEYS {
                    shared.set(format!("{t}/{k}"), k.to_le_bytes().to_vec());
                }
            });
        }
    });
    for t in 0..THREADS {
        for k in 0..KEYS {
            assert_eq!(
                shared.get(&format!("{t}/{k}")),
                Some(k.to_le_bytes().to_vec())
            );
        }
    }
}

#[test]
fn exactly_one_concurrent_batch_claims_a_key() {
    const THREADS: usize = 8;
    const ROUNDS: usize = 200;
    let (shared, _) = shared();
    let barrier = Barrier::new(THREADS);

    for round in 0..ROUNDS {
        shared.set("ticket", b"t".to_vec());
        let winners: usize = thread::scope(|s| {
            let handles: Vec<_> = (0..THREADS)
                .map(|t| {
                    let (shared, barrier) = (&shared, &barrier);
                    s.spawn(move || {
                        let mut batch = Batch::new();
                        batch.remove("ticket");
                        batch.put(format!("winner/{round}"), vec![u8::try_from(t).unwrap()]);
                        barrier.wait();
                        shared.apply(batch).is_ok()
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| usize::from(h.join().unwrap()))
                .sum()
        });
        assert_eq!(winners, 1, "round {round}");
        assert!(shared.get(&format!("winner/{round}")).is_some());
    }
}

#[test]
fn readers_never_see_half_a_batch() {
    // Each batch writes counter `i` to "b" and then to "a". If a reader could
    // observe a half-applied batch, it could read "b" = i and then "a" = i - 1.
    // With atomic batches, "a" read after "b" is always at least "b".
    const WRITES: u64 = 5_000;
    let (shared, _) = shared();
    shared.set("a", 0u64.to_le_bytes().to_vec());
    shared.set("b", 0u64.to_le_bytes().to_vec());
    let done = AtomicBool::new(false);
    let read = |key| u64::from_le_bytes(shared.get(key).unwrap().try_into().unwrap());

    thread::scope(|s| {
        s.spawn(|| {
            for i in 1..=WRITES {
                let mut batch = Batch::new();
                batch.put("b", i.to_le_bytes().to_vec());
                batch.put("a", i.to_le_bytes().to_vec());
                shared.apply(batch).unwrap();
            }
            done.store(true, Ordering::Release);
        });
        for _ in 0..4 {
            s.spawn(|| {
                while !done.load(Ordering::Acquire) {
                    let b = read("b");
                    let a = read("a");
                    assert!(a >= b, "torn batch: read b = {b}, then a = {a}");
                }
            });
        }
    });
    assert_eq!((read("a"), read("b")), (WRITES, WRITES));
}

/// A clock that panics on demand, to poison the store's lock mid-write.
#[derive(Clone)]
struct TrapClock(Arc<AtomicBool>);

impl Clock for TrapClock {
    fn now_millis(&self) -> u64 {
        assert!(!self.0.load(Ordering::SeqCst), "trap clock sprung");
        0
    }
}

#[test]
fn panic_while_holding_lock_poisons_every_handle() {
    let trap = Arc::new(AtomicBool::new(false));
    let shared = SharedStore::new(Store::new(TrapClock(Arc::clone(&trap))));
    shared.set("k", b"v".to_vec());

    trap.store(true, Ordering::SeqCst);
    let mut batch = Batch::new();
    batch.put("k", b"x".to_vec());
    let writer = shared.clone();
    // `apply` reads the clock while holding the write lock.
    assert!(thread::spawn(move || writer.apply(batch)).join().is_err());
    trap.store(false, Ordering::SeqCst);

    let reader = shared.clone();
    let result = panic::catch_unwind(move || reader.get("k"));
    let payload = result.unwrap_err();
    let message = payload.downcast_ref::<String>().map(String::as_str).unwrap_or_default();
    assert!(message.contains("poisoned"), "{message}");
}

#[test]
fn debug_shows_counters_but_not_values() {
    let (shared, _) = shared();
    shared.set("k", b"secret-value".to_vec());
    assert!(shared.get("k").is_some());
    let debug = format!("{shared:?}");
    assert!(debug.contains("hits: 1"), "{debug}");
    assert!(!debug.contains("secret"), "{debug}");
}

#[test]
fn shared_store_is_send_sync_and_clone() {
    fn assert_traits<T: Send + Sync + Clone + 'static>() {}
    assert_traits::<SharedStore<SystemClock>>();
    assert_traits::<SharedStore<ManualClock>>();
}
