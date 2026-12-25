//! Behavioral tests for `Notifier`.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::Duration;

use notifier::Notifier;
use notifier::transport::{Transport, TransportError};

/// Records every send attempt and replays scripted outcomes (default: success).
#[derive(Default)]
struct Scripted {
    outcomes: Mutex<VecDeque<Result<(), TransportError>>>,
    attempts: Mutex<Vec<(String, String)>>,
    delay: Option<Duration>,
}

impl Scripted {
    fn with_outcomes(outcomes: impl IntoIterator<Item = Result<(), TransportError>>) -> Self {
        Self {
            outcomes: Mutex::new(outcomes.into_iter().collect()),
            ..Self::default()
        }
    }

    fn attempts(&self) -> Vec<(String, String)> {
        self.attempts.lock().unwrap().clone()
    }
}

impl Transport for Scripted {
    fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        self.attempts
            .lock()
            .unwrap()
            .push((recipient.to_owned(), message.to_owned()));
        if let Some(d) = self.delay {
            thread::sleep(d);
        }
        self.outcomes.lock().unwrap().pop_front().unwrap_or(Ok(()))
    }
}

fn fail(reason: &str) -> Result<(), TransportError> {
    Err(TransportError {
        reason: reason.to_owned(),
    })
}

#[test]
fn delivers_and_counts() {
    let n = Notifier::new(Scripted::default());
    n.notify("alice", "disk full").unwrap();
    n.notify("bob", "disk full").unwrap();
    n.notify("alice", "cpu hot").unwrap();
    assert_eq!(n.sent_count(), 3);
    assert_eq!(n.transport().attempts().len(), 3);
}

#[test]
fn duplicate_pair_is_skipped_but_succeeds() {
    let n = Notifier::new(Scripted::default());
    n.notify("alice", "disk full").unwrap();
    n.notify("alice", "disk full").unwrap();
    assert_eq!(n.sent_count(), 1);
    assert_eq!(n.transport().attempts().len(), 1);
}

#[test]
fn pair_identity_does_not_collide_on_concatenation() {
    let n = Notifier::new(Scripted::default());
    n.notify("ab", "c").unwrap();
    n.notify("a", "bc").unwrap();
    assert_eq!(n.sent_count(), 2);
}

#[test]
fn single_failure_is_retried() {
    let n = Notifier::new(Scripted::with_outcomes([fail("timeout")]));
    n.notify("alice", "disk full").unwrap();
    assert_eq!(n.sent_count(), 1);
    assert_eq!(n.transport().attempts().len(), 2);
}

#[test]
fn double_failure_returns_retry_error() {
    let n = Notifier::new(Scripted::with_outcomes([fail("first"), fail("second")]));
    let err = n.notify("alice", "disk full").unwrap_err();
    assert_eq!(err.reason, "second");
    assert_eq!(n.sent_count(), 0);
    assert_eq!(n.transport().attempts().len(), 2, "exactly one retry");
}

#[test]
fn failed_pair_is_not_remembered() {
    let n = Notifier::new(Scripted::with_outcomes([fail("a"), fail("b")]));
    assert!(n.notify("alice", "disk full").is_err());
    n.notify("alice", "disk full").unwrap();
    assert_eq!(n.sent_count(), 1);
    assert_eq!(n.transport().attempts().len(), 3);
}

#[test]
fn concurrent_same_pair_is_delivered_once() {
    const THREADS: usize = 16;
    let n = Notifier::new(Scripted {
        delay: Some(Duration::from_millis(20)),
        ..Scripted::default()
    });
    let barrier = Barrier::new(THREADS);
    thread::scope(|s| {
        for _ in 0..THREADS {
            s.spawn(|| {
                barrier.wait();
                n.notify("alice", "disk full").unwrap();
            });
        }
    });
    assert_eq!(n.sent_count(), 1);
    assert_eq!(n.transport().attempts().len(), 1);
}

#[test]
fn concurrent_distinct_pairs_are_all_delivered() {
    const THREADS: usize = 8;
    const PER_THREAD: usize = 50;
    let n = Arc::new(Notifier::new(Scripted::default()));
    let handles: Vec<_> = (0..THREADS)
        .map(|t| {
            let n = Arc::clone(&n);
            thread::spawn(move || {
                for i in 0..PER_THREAD {
                    // Every pair is sent twice; the second is a duplicate.
                    n.notify(&format!("user{t}"), &format!("alert {i}")).unwrap();
                    n.notify(&format!("user{t}"), &format!("alert {i}")).unwrap();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(n.sent_count(), THREADS * PER_THREAD);
    assert_eq!(n.transport().attempts().len(), THREADS * PER_THREAD);
}

/// Fails every attempt for the first caller, then succeeds.
struct FailsFirstCaller {
    attempts: AtomicUsize,
}

impl Transport for FailsFirstCaller {
    fn send(&self, _: &str, _: &str) -> Result<(), TransportError> {
        let n = self.attempts.fetch_add(1, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(20));
        if n < 2 { fail("down") } else { Ok(()) }
    }
}

#[test]
fn waiter_takes_over_after_in_flight_send_fails() {
    let n = Notifier::new(FailsFirstCaller {
        attempts: AtomicUsize::new(0),
    });
    let barrier = Barrier::new(2);
    let results: Vec<_> = thread::scope(|s| {
        let hs: Vec<_> = (0..2)
            .map(|_| {
                s.spawn(|| {
                    barrier.wait();
                    n.notify("alice", "disk full")
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(n.sent_count(), 1);
    assert_eq!(n.transport().attempts.load(Ordering::SeqCst), 3);
}

/// Panics on its first attempt, succeeds afterwards.
struct PanicsOnce {
    attempts: AtomicUsize,
}

impl Transport for PanicsOnce {
    fn send(&self, _: &str, _: &str) -> Result<(), TransportError> {
        assert!(self.attempts.fetch_add(1, Ordering::SeqCst) != 0, "transport exploded");
        Ok(())
    }
}

#[test]
fn transport_panic_does_not_wedge_the_pair() {
    let n = Notifier::new(PanicsOnce {
        attempts: AtomicUsize::new(0),
    });
    thread::scope(|s| {
        assert!(s.spawn(|| n.notify("alice", "disk full")).join().is_err());
    });
    // Would block forever if the in-flight marker leaked.
    n.notify("alice", "disk full").unwrap();
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn notifier_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Notifier<Scripted>>();
}

#[test]
fn debug_reports_count() {
    let n = Notifier::new(Scripted::default());
    n.notify("alice", "disk full").unwrap();
    assert!(format!("{n:?}").contains("sent: 1"));
}
