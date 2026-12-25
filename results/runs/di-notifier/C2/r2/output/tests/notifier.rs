//! Behavioural tests for `Notifier`.

use std::collections::VecDeque;
use std::error::Error as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::Duration;

use notifier::Notifier;
use notifier::transport::{Transport, TransportError};

/// Outcome a scripted transport produces for one `send` call.
#[derive(Debug, Clone, Copy)]
enum Outcome {
    Ok,
    Fail,
    Panic,
}

/// Test transport: records attempts and plays back scripted outcomes
/// (defaulting to success once the script runs out).
#[derive(Default)]
struct FakeTransport {
    script: Mutex<VecDeque<Outcome>>,
    attempts: Mutex<Vec<(String, String)>>,
    delay: Duration,
}

impl FakeTransport {
    fn scripted(outcomes: &[Outcome]) -> Self {
        Self {
            script: Mutex::new(outcomes.iter().copied().collect()),
            ..Self::default()
        }
    }

    fn slow(delay: Duration) -> Self {
        Self {
            delay,
            ..Self::default()
        }
    }
}

impl Transport for FakeTransport {
    fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        self.attempts
            .lock()
            .unwrap()
            .push((recipient.to_owned(), message.to_owned()));
        thread::sleep(self.delay);
        let outcome = self.script.lock().unwrap().pop_front().unwrap_or(Outcome::Ok);
        match outcome {
            Outcome::Ok => Ok(()),
            Outcome::Fail => Err(TransportError {
                reason: "unreachable".into(),
            }),
            Outcome::Panic => panic!("transport blew up"),
        }
    }
}

/// Lets a test keep a handle on the transport after handing it to the notifier.
struct Shared(Arc<FakeTransport>);

impl Transport for Shared {
    fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        self.0.send(recipient, message)
    }
}

fn attempts(t: &FakeTransport) -> Vec<(String, String)> {
    t.attempts.lock().unwrap().clone()
}

fn pair(r: &str, m: &str) -> (String, String) {
    (r.to_owned(), m.to_owned())
}

#[test]
fn notifier_is_send_sync_and_debug() {
    fn assert_traits<T: Send + Sync + std::fmt::Debug>() {}
    assert_traits::<Notifier<Shared>>();
    assert_traits::<notifier::NotifyError>();
}

#[test]
fn takes_transport_by_value() {
    let notifier = Notifier::new(FakeTransport::default());
    notifier.notify("ops", "disk full").unwrap();
    assert_eq!(notifier.sent_count(), 1);
}

#[test]
fn delivers_message_to_recipient() {
    let transport = Arc::new(FakeTransport::default());
    let notifier = Notifier::new(Shared(Arc::clone(&transport)));

    notifier.notify("ops@example.com", "disk full").unwrap();

    assert_eq!(attempts(&transport), [pair("ops@example.com", "disk full")]);
    assert_eq!(notifier.sent_count(), 1);
}

#[test]
fn duplicate_is_skipped_and_succeeds() {
    let transport = Arc::new(FakeTransport::default());
    let notifier = Notifier::new(Shared(Arc::clone(&transport)));

    notifier.notify("ops", "disk full").unwrap();
    notifier.notify("ops", "disk full").unwrap();

    assert_eq!(attempts(&transport).len(), 1);
    assert_eq!(notifier.sent_count(), 1);
}

#[test]
fn dedup_is_per_recipient_and_message() {
    let transport = Arc::new(FakeTransport::default());
    let notifier = Notifier::new(Shared(Arc::clone(&transport)));

    notifier.notify("ops", "disk full").unwrap();
    notifier.notify("dev", "disk full").unwrap();
    notifier.notify("ops", "cpu hot").unwrap();

    assert_eq!(attempts(&transport).len(), 3);
    assert_eq!(notifier.sent_count(), 3);
}

#[test]
fn dedup_key_does_not_confuse_field_boundaries() {
    let transport = Arc::new(FakeTransport::default());
    let notifier = Notifier::new(Shared(Arc::clone(&transport)));

    notifier.notify("a", "bc").unwrap();
    notifier.notify("ab", "c").unwrap();

    assert_eq!(notifier.sent_count(), 2);
}

#[test]
fn dedup_is_per_notifier() {
    let transport = Arc::new(FakeTransport::default());
    let first = Notifier::new(Shared(Arc::clone(&transport)));
    let second = Notifier::new(Shared(Arc::clone(&transport)));

    first.notify("ops", "disk full").unwrap();
    second.notify("ops", "disk full").unwrap();

    assert_eq!(attempts(&transport).len(), 2);
}

#[test]
fn single_failure_is_retried() {
    let transport = Arc::new(FakeTransport::scripted(&[Outcome::Fail, Outcome::Ok]));
    let notifier = Notifier::new(Shared(Arc::clone(&transport)));

    notifier.notify("ops", "disk full").unwrap();

    assert_eq!(attempts(&transport).len(), 2);
    assert_eq!(notifier.sent_count(), 1);
}

#[test]
fn double_failure_is_reported_without_further_retries() {
    let transport = Arc::new(FakeTransport::scripted(&[Outcome::Fail, Outcome::Fail]));
    let notifier = Notifier::new(Shared(Arc::clone(&transport)));

    let err = notifier.notify("ops", "disk full").unwrap_err();

    assert_eq!(attempts(&transport).len(), 2);
    assert_eq!(notifier.sent_count(), 0);
    assert_eq!(err.transport_error().reason, "unreachable");
    assert!(err.source().is_some());
}

#[test]
fn failed_pair_is_not_remembered() {
    let transport = Arc::new(FakeTransport::scripted(&[Outcome::Fail, Outcome::Fail]));
    let notifier = Notifier::new(Shared(Arc::clone(&transport)));

    notifier.notify("ops", "disk full").unwrap_err();
    notifier.notify("ops", "disk full").unwrap();
    notifier.notify("ops", "disk full").unwrap();

    assert_eq!(attempts(&transport).len(), 3);
    assert_eq!(notifier.sent_count(), 1);
}

#[test]
fn transport_panic_releases_pair() {
    let transport = Arc::new(FakeTransport::scripted(&[Outcome::Panic]));
    let notifier = Notifier::new(Shared(Arc::clone(&transport)));

    let panicked = catch_unwind(AssertUnwindSafe(|| notifier.notify("ops", "disk full")));
    assert!(panicked.is_err());

    // Must neither deadlock nor treat the pair as sent.
    notifier.notify("ops", "disk full").unwrap();
    assert_eq!(attempts(&transport).len(), 2);
    assert_eq!(notifier.sent_count(), 1);
}

#[test]
fn concurrent_duplicates_are_sent_once() {
    const THREADS: usize = 16;
    let transport = Arc::new(FakeTransport::slow(Duration::from_millis(50)));
    let notifier = Arc::new(Notifier::new(Shared(Arc::clone(&transport))));
    let barrier = Arc::new(Barrier::new(THREADS));

    let handles: Vec<_> = (0..THREADS)
        .map(|_| {
            let notifier = Arc::clone(&notifier);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                notifier.notify("ops", "disk full")
            })
        })
        .collect();

    for h in handles {
        h.join().unwrap().unwrap();
    }
    assert_eq!(attempts(&transport).len(), 1);
    assert_eq!(notifier.sent_count(), 1);
}

#[test]
fn concurrent_distinct_messages_are_all_sent_in_parallel() {
    const THREADS: usize = 8;
    let delay = Duration::from_millis(200);
    let transport = Arc::new(FakeTransport::slow(delay));
    let notifier = Arc::new(Notifier::new(Shared(Arc::clone(&transport))));
    let barrier = Arc::new(Barrier::new(THREADS));

    let start = std::time::Instant::now();
    let handles: Vec<_> = (0..THREADS)
        .map(|i| {
            let notifier = Arc::clone(&notifier);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                notifier.notify("ops", &format!("alert {i}"))
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap().unwrap();
    }

    assert_eq!(notifier.sent_count(), THREADS);
    assert_eq!(attempts(&transport).len(), THREADS);
    // Serialised delivery would take THREADS * delay.
    assert!(start.elapsed() < delay * u32::try_from(THREADS).unwrap() / 2);
}

#[test]
fn waiter_takes_over_after_concurrent_failure() {
    // First thread: both attempts fail. Second thread, which was waiting on the
    // same pair, then makes its own attempt and succeeds.
    let transport = Arc::new(FakeTransport {
        script: Mutex::new([Outcome::Fail, Outcome::Fail].into()),
        delay: Duration::from_millis(50),
        ..FakeTransport::default()
    });
    let notifier = Arc::new(Notifier::new(Shared(Arc::clone(&transport))));
    let barrier = Arc::new(Barrier::new(2));

    let handles: Vec<_> = (0..2)
        .map(|_| {
            let notifier = Arc::clone(&notifier);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                notifier.notify("ops", "disk full")
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();

    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(attempts(&transport).len(), 3);
    assert_eq!(notifier.sent_count(), 1);
}

#[test]
fn sent_count_is_exact_under_contention() {
    const THREADS: usize = 8;
    const PER_THREAD: usize = 200;
    let calls = Arc::new(AtomicUsize::new(0));
    let notifier = Arc::new(Notifier::new(FakeTransport::default()));

    let handles: Vec<_> = (0..THREADS)
        .map(|_| {
            let notifier = Arc::clone(&notifier);
            let calls = Arc::clone(&calls);
            thread::spawn(move || {
                // Every thread sends the same PER_THREAD messages.
                for i in 0..PER_THREAD {
                    notifier.notify("ops", &format!("m{i}")).unwrap();
                    calls.fetch_add(1, Ordering::Relaxed);
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }

    assert_eq!(calls.load(Ordering::Relaxed), THREADS * PER_THREAD);
    assert_eq!(notifier.sent_count(), PER_THREAD);
}

#[test]
fn debug_does_not_leak_content() {
    let notifier = Notifier::new(FakeTransport::default());
    notifier.notify("secret@example.com", "password reset").unwrap();
    let debug = format!("{notifier:?}");
    assert!(!debug.contains("secret"));
    assert!(debug.contains("sent_count: 1"));
}
