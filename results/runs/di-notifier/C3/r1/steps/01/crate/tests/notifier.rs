use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::Duration;

use notifier::Notifier;
use notifier::transport::{Transport, TransportError};

/// Fake transport: pops scripted outcomes (default success), records deliveries.
#[derive(Default)]
struct Fake {
    script: Mutex<VecDeque<bool>>,
    attempts: AtomicUsize,
    delivered: Mutex<Vec<(String, String)>>,
    delay: Duration,
}

impl Fake {
    fn scripted(outcomes: &[bool]) -> Self {
        Self {
            script: Mutex::new(outcomes.iter().copied().collect()),
            ..Self::default()
        }
    }
}

impl Transport for Fake {
    fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        let n = self.attempts.fetch_add(1, Ordering::SeqCst);
        thread::sleep(self.delay);
        if self.script.lock().unwrap().pop_front().unwrap_or(true) {
            self.delivered
                .lock()
                .unwrap()
                .push((recipient.into(), message.into()));
            Ok(())
        } else {
            Err(TransportError {
                reason: format!("attempt {n}"),
            })
        }
    }
}

/// Lets a test keep a handle on the fake after moving it into a notifier.
struct Handle(Arc<Fake>);

impl Transport for Handle {
    fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        self.0.send(recipient, message)
    }
}

#[test]
fn duplicate_pair_is_skipped() {
    let fake = Arc::new(Fake::default());
    let n = Notifier::new(Handle(Arc::clone(&fake)));
    n.notify("a", "x").unwrap();
    n.notify("a", "x").unwrap();
    assert_eq!(fake.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn distinct_pairs_are_all_sent() {
    let fake = Arc::new(Fake::default());
    let n = Notifier::new(Handle(Arc::clone(&fake)));
    n.notify("a", "x").unwrap();
    n.notify("a", "y").unwrap();
    n.notify("b", "x").unwrap();
    assert_eq!(n.sent_count(), 3);
    assert_eq!(fake.delivered.lock().unwrap().len(), 3);
}

#[test]
fn pair_boundaries_do_not_collide() {
    let fake = Arc::new(Fake::default());
    let n = Notifier::new(Handle(Arc::clone(&fake)));
    n.notify("ab", "c").unwrap();
    n.notify("a", "bc").unwrap();
    assert_eq!(n.sent_count(), 2);
}

#[test]
fn single_failure_is_retried() {
    let fake = Arc::new(Fake::scripted(&[false, true]));
    let n = Notifier::new(Handle(Arc::clone(&fake)));
    n.notify("a", "x").unwrap();
    assert_eq!(fake.attempts.load(Ordering::SeqCst), 2);
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn double_failure_is_reported_with_retry_error() {
    let fake = Arc::new(Fake::scripted(&[false, false]));
    let n = Notifier::new(Handle(Arc::clone(&fake)));
    let err = n.notify("a", "x").unwrap_err();
    assert_eq!(err.reason, "attempt 1");
    assert_eq!(fake.attempts.load(Ordering::SeqCst), 2);
    assert_eq!(n.sent_count(), 0);
}

#[test]
fn failed_pair_can_be_sent_later() {
    let fake = Arc::new(Fake::scripted(&[false, false]));
    let n = Notifier::new(Handle(Arc::clone(&fake)));
    n.notify("a", "x").unwrap_err();
    n.notify("a", "x").unwrap();
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn concurrent_duplicates_are_delivered_once() {
    let fake = Arc::new(Fake {
        delay: Duration::from_millis(20),
        ..Fake::default()
    });
    let n = Arc::new(Notifier::new(Handle(Arc::clone(&fake))));
    let barrier = Arc::new(Barrier::new(16));
    let handles: Vec<_> = (0..16)
        .map(|_| {
            let (n, barrier) = (Arc::clone(&n), Arc::clone(&barrier));
            thread::spawn(move || {
                barrier.wait();
                n.notify("a", "x")
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap().unwrap();
    }
    assert_eq!(fake.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn concurrent_waiter_takes_over_after_failure() {
    // First claimant fails both attempts; the waiting thread must then send.
    let fake = Arc::new(Fake {
        delay: Duration::from_millis(20),
        ..Fake::scripted(&[false, false])
    });
    let n = Arc::new(Notifier::new(Handle(Arc::clone(&fake))));
    let barrier = Arc::new(Barrier::new(2));
    let handles: Vec<_> = (0..2)
        .map(|_| {
            let (n, barrier) = (Arc::clone(&n), Arc::clone(&barrier));
            thread::spawn(move || {
                barrier.wait();
                n.notify("a", "x")
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(fake.attempts.load(Ordering::SeqCst), 3);
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn concurrent_distinct_pairs_count_correctly() {
    let fake = Arc::new(Fake::default());
    let n = Arc::new(Notifier::new(Handle(Arc::clone(&fake))));
    let handles: Vec<_> = (0..8)
        .map(|t| {
            let n = Arc::clone(&n);
            thread::spawn(move || {
                for i in 0..50 {
                    // Every thread sends the same 50 messages to its own recipient,
                    // plus the same broadcast that all threads share.
                    n.notify(&format!("r{t}"), &format!("m{i}")).unwrap();
                    n.notify("all", &format!("m{i}")).unwrap();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(n.sent_count(), 8 * 50 + 50);
    assert_eq!(fake.delivered.lock().unwrap().len(), n.sent_count());
}

#[test]
fn panicking_transport_does_not_block_others() {
    struct PanicOnce(AtomicUsize);
    impl Transport for PanicOnce {
        fn send(&self, _: &str, _: &str) -> Result<(), TransportError> {
            assert!(self.0.fetch_add(1, Ordering::SeqCst) > 0, "boom");
            Ok(())
        }
    }
    let n = Arc::new(Notifier::new(PanicOnce(AtomicUsize::new(0))));
    let n2 = Arc::clone(&n);
    assert!(thread::spawn(move || n2.notify("a", "x")).join().is_err());
    n.notify("a", "x").unwrap();
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn notifier_is_send_and_sync() {
    fn check<T: Send + Sync>() {}
    check::<Notifier<Fake>>();
}
