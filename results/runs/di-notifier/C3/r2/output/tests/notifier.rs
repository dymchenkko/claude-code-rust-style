//! Behavioral tests for `Notifier`.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::Duration;

use notifier::Notifier;
use notifier::transport::{Transport, TransportError};

/// Records every call; fails the first `failures` calls, optionally sleeps per call.
#[derive(Default)]
struct Fake {
    failures: AtomicUsize,
    delay: Duration,
    calls: Mutex<Vec<(String, String)>>,
}

impl Fake {
    fn failing(n: usize) -> Self {
        Self {
            failures: AtomicUsize::new(n),
            ..Self::default()
        }
    }

    fn slow(delay: Duration) -> Self {
        Self {
            delay,
            ..Self::default()
        }
    }

    fn calls(&self) -> Vec<(String, String)> {
        self.calls.lock().unwrap().clone()
    }
}

impl Transport for Fake {
    fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        self.calls
            .lock()
            .unwrap()
            .push((recipient.to_owned(), message.to_owned()));
        thread::sleep(self.delay);
        let fail = self
            .failures
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok();
        if fail {
            Err(TransportError {
                reason: "down".into(),
            })
        } else {
            Ok(())
        }
    }
}

/// Lets a test keep inspecting a `Fake` after handing it to a notifier.
struct Shared(Arc<Fake>);

impl Transport for Shared {
    fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        self.0.send(recipient, message)
    }
}

fn pair(r: &str, m: &str) -> (String, String) {
    (r.to_owned(), m.to_owned())
}

#[test]
fn delivers_through_transport() {
    let fake = Arc::new(Fake::default());
    let n = Notifier::new(Shared(Arc::clone(&fake)));

    n.notify("alice", "disk full").unwrap();

    assert_eq!(fake.calls(), [pair("alice", "disk full")]);
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn duplicate_pair_is_skipped_and_succeeds() {
    let fake = Arc::new(Fake::default());
    let n = Notifier::new(Shared(Arc::clone(&fake)));

    n.notify("alice", "disk full").unwrap();
    n.notify("alice", "disk full").unwrap();

    assert_eq!(fake.calls().len(), 1);
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn pairs_differing_in_either_field_are_distinct() {
    let fake = Arc::new(Fake::default());
    let n = Notifier::new(Shared(Arc::clone(&fake)));

    n.notify("alice", "disk full").unwrap();
    n.notify("bob", "disk full").unwrap();
    n.notify("alice", "cpu hot").unwrap();

    assert_eq!(fake.calls().len(), 3);
    assert_eq!(n.sent_count(), 3);
}

#[test]
fn single_failure_is_retried() {
    let fake = Arc::new(Fake::failing(1));
    let n = Notifier::new(Shared(Arc::clone(&fake)));

    n.notify("alice", "disk full").unwrap();

    assert_eq!(
        fake.calls(),
        [pair("alice", "disk full"), pair("alice", "disk full")]
    );
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn double_failure_is_reported_and_not_remembered() {
    let fake = Arc::new(Fake::failing(2));
    let n = Notifier::new(Shared(Arc::clone(&fake)));

    let err = n.notify("alice", "disk full").unwrap_err();
    assert_eq!(err.reason, "down");
    assert_eq!(fake.calls().len(), 2, "exactly one retry");
    assert_eq!(n.sent_count(), 0);

    // A later call for the same pair tries again rather than being skipped.
    n.notify("alice", "disk full").unwrap();
    assert_eq!(fake.calls().len(), 3);
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn concurrent_same_pair_is_delivered_once() {
    const THREADS: usize = 16;
    let fake = Arc::new(Fake::slow(Duration::from_millis(50)));
    let n = Notifier::new(Shared(Arc::clone(&fake)));
    let barrier = Barrier::new(THREADS);

    thread::scope(|s| {
        for _ in 0..THREADS {
            s.spawn(|| {
                barrier.wait();
                n.notify("alice", "disk full").unwrap();
            });
        }
    });

    assert_eq!(fake.calls().len(), 1);
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn concurrent_distinct_pairs_are_all_delivered() {
    const THREADS: usize = 8;
    const PER_THREAD: usize = 50;
    let fake = Arc::new(Fake::default());
    let n = Notifier::new(Shared(Arc::clone(&fake)));

    thread::scope(|s| {
        for t in 0..THREADS {
            let n = &n;
            s.spawn(move || {
                for i in 0..PER_THREAD {
                    n.notify(format!("user{t}"), format!("alert {i}")).unwrap();
                    // Every thread also hammers one shared pair.
                    n.notify("all", "shared").unwrap();
                }
            });
        }
    });

    let expected = THREADS * PER_THREAD + 1;
    assert_eq!(fake.calls().len(), expected);
    assert_eq!(n.sent_count(), expected);
}

#[test]
fn waiter_takes_over_when_in_flight_delivery_fails() {
    // First thread's attempt and retry both fail; the waiting thread must then
    // deliver itself instead of reporting success or hanging.
    let fake = Arc::new(Fake {
        failures: AtomicUsize::new(2),
        delay: Duration::from_millis(50),
        ..Fake::default()
    });
    let n = Notifier::new(Shared(Arc::clone(&fake)));
    let barrier = Barrier::new(2);

    let results: Vec<_> = thread::scope(|s| {
        let handles: Vec<_> = (0..2)
            .map(|_| {
                s.spawn(|| {
                    barrier.wait();
                    n.notify("alice", "disk full")
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(results.iter().filter(|r| r.is_err()).count(), 1);
    assert_eq!(fake.calls().len(), 3);
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn transport_panic_does_not_wedge_pair() {
    struct PanicOnce(AtomicUsize);
    impl Transport for PanicOnce {
        fn send(&self, _: &str, _: &str) -> Result<(), TransportError> {
            assert!(
                self.0.fetch_add(1, Ordering::SeqCst) > 0,
                "transport exploded"
            );
            Ok(())
        }
    }

    let n = Notifier::new(PanicOnce(AtomicUsize::new(0)));
    let panicked = thread::scope(|s| s.spawn(|| n.notify("alice", "disk full")).join().is_err());
    assert!(panicked);

    n.notify("alice", "disk full").unwrap();
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn notifier_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Notifier<Fake>>();
}
