#[macro_use]
mod support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use notifier::Notifier;
use notifier::transport::{Transport, TransportError};

/// Records deliveries; fails the first `failures` calls.
struct Recorder {
    log: Arc<Mutex<Vec<(String, String)>>>,
    failures: AtomicUsize,
}

impl Recorder {
    fn new(failures: usize) -> (Self, Arc<Mutex<Vec<(String, String)>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        (Self { log: Arc::clone(&log), failures: AtomicUsize::new(failures) }, log)
    }
}

impl Transport for Recorder {
    fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        if self.failures.load(Ordering::SeqCst) > 0 {
            self.failures.fetch_sub(1, Ordering::SeqCst);
            return Err(TransportError { reason: "flaky".into() });
        }
        self.log.lock().expect("lock").push((recipient.to_string(), message.to_string()));
        Ok(())
    }
}

#[test]
fn delivers_and_deduplicates() {
    let (transport, log) = Recorder::new(0);
    let n = v!(Notifier::new(transport));
    assert!(!failed!(n.notify("ops", "disk full")));
    assert!(!failed!(n.notify("ops", "disk full")));
    assert!(!failed!(n.notify("dev", "disk full")));
    let owned = String::from("cpu hot");
    assert!(!failed!(n.notify("ops", &owned)));
    assert_eq!(n.sent_count(), 3);
    assert_eq!(log.lock().expect("lock").len(), 3);
}

#[test]
fn retries_once() {
    let (transport, log) = Recorder::new(1);
    let n = v!(Notifier::new(transport));
    assert!(!failed!(n.notify("ops", "a")));
    assert_eq!(log.lock().expect("lock").len(), 1);
}

#[test]
fn reports_persistent_failure() {
    let (transport, _log) = Recorder::new(2);
    let n = v!(Notifier::new(transport));
    assert!(failed!(n.notify("ops", "a")));
    assert_eq!(n.sent_count(), 0);
    // A failed message was not delivered, so it is not deduplicated.
    assert!(!failed!(n.notify("ops", "a")));
    assert_eq!(n.sent_count(), 1);
}

#[test]
fn concurrent_notify() {
    let (transport, log) = Recorder::new(0);
    let n = v!(Notifier::new(transport));
    let n = &n;
    std::thread::scope(|s| {
        for t in 0..4 {
            s.spawn(move || {
                for i in 0..25 {
                    let _ = n.notify("ops", &format!("{t}-{i}"));
                }
            });
        }
    });
    assert_eq!(n.sent_count(), 100);
    assert_eq!(log.lock().expect("lock").len(), 100);
}
