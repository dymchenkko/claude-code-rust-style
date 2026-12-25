//! Deduplicating, retrying delivery on top of a [`Transport`].

use std::collections::HashMap;
use std::sync::{Condvar, Mutex, MutexGuard};

use crate::transport::{Transport, TransportError};

type Key = (String, String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    /// Some thread is currently sending this pair.
    InFlight,
    /// This pair was delivered successfully.
    Sent,
}

#[derive(Default)]
struct State {
    pairs: HashMap<Key, Status>,
    sent: usize,
}

/// Sends alerts through a [`Transport`], skipping duplicates and retrying once on failure.
///
/// `Notifier` is `Send + Sync`; share it between threads with an `Arc` or scoped threads.
///
/// Concurrent calls with the same (recipient, message) pair never deliver it twice: while
/// one call is sending, others with the same pair wait for its outcome. If that send
/// succeeds they return `Ok(())` without sending; if it fails, the next waiter makes its own
/// attempt. Calls with different pairs send in parallel.
pub struct Notifier<T: Transport> {
    transport: T,
    state: Mutex<State>,
    done: Condvar,
}

impl<T: Transport> Notifier<T> {
    /// Creates a notifier that delivers through `transport`.
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            state: Mutex::new(State::default()),
            done: Condvar::new(),
        }
    }

    /// Sends `message` to `recipient`.
    ///
    /// Returns `Ok(())` immediately if this notifier already delivered the same pair. On a
    /// transport failure the send is retried once; if the retry also fails, its error is
    /// returned and the pair is not marked as sent, so a later call will try again.
    pub fn notify(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        let key: Key = (recipient.to_owned(), message.to_owned());

        let mut state = self.lock();
        loop {
            match state.pairs.get(&key) {
                Some(Status::Sent) => return Ok(()),
                Some(Status::InFlight) => state = self.wait(state),
                None => break,
            }
        }
        state.pairs.insert(key.clone(), Status::InFlight);
        drop(state);

        // Clears the in-flight marker even if the transport panics, so waiters don't hang.
        let mut guard = InFlightGuard { notifier: self, key: Some(key) };

        let result = self
            .transport
            .send(recipient, message)
            .or_else(|_| self.transport.send(recipient, message));

        if result.is_ok() {
            guard.mark_sent();
        }
        result
    }

    /// Number of messages actually delivered by the transport.
    pub fn sent_count(&self) -> usize {
        self.lock().sent
    }

    /// Returns the underlying transport.
    pub fn transport(&self) -> &T {
        &self.transport
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // The lock is never held across user code, so poisoning can't leave the state
        // inconsistent; recover rather than propagate.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wait<'a>(&self, guard: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        self.done.wait(guard).unwrap_or_else(|e| e.into_inner())
    }
}

struct InFlightGuard<'a, T: Transport> {
    notifier: &'a Notifier<T>,
    key: Option<Key>,
}

impl<T: Transport> InFlightGuard<'_, T> {
    fn mark_sent(&mut self) {
        if let Some(key) = self.key.take() {
            let mut state = self.notifier.lock();
            state.pairs.insert(key, Status::Sent);
            state.sent += 1;
            drop(state);
            self.notifier.done.notify_all();
        }
    }
}

impl<T: Transport> Drop for InFlightGuard<'_, T> {
    fn drop(&mut self) {
        if let Some(key) = self.key.take() {
            self.notifier.lock().pairs.remove(&key);
            self.notifier.done.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;
    use std::time::Duration;

    /// Records every send attempt; fails according to a scripted queue (default: succeed).
    #[derive(Default)]
    struct FakeTransport {
        attempts: Mutex<Vec<Key>>,
        script: Mutex<VecDeque<bool>>,
        delay: Duration,
    }

    impl FakeTransport {
        fn failing(pattern: &[bool]) -> Self {
            Self { script: Mutex::new(pattern.iter().copied().collect()), ..Self::default() }
        }
        fn attempts(&self) -> Vec<Key> {
            self.attempts.lock().unwrap().clone()
        }
    }

    impl Transport for FakeTransport {
        fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
            self.attempts.lock().unwrap().push((recipient.into(), message.into()));
            thread::sleep(self.delay);
            let ok = self.script.lock().unwrap().pop_front().unwrap_or(true);
            if ok { Ok(()) } else { Err(TransportError { reason: "down".into() }) }
        }
    }

    #[test]
    fn sends_and_counts() {
        let n = Notifier::new(FakeTransport::default());
        n.notify("ops", "disk full").unwrap();
        n.notify("ops", "cpu hot").unwrap();
        n.notify("dev", "disk full").unwrap();
        assert_eq!(n.sent_count(), 3);
        assert_eq!(n.transport().attempts().len(), 3);
    }

    #[test]
    fn duplicate_is_skipped_and_succeeds() {
        let n = Notifier::new(FakeTransport::default());
        n.notify("ops", "disk full").unwrap();
        n.notify("ops", "disk full").unwrap();
        assert_eq!(n.sent_count(), 1);
        assert_eq!(n.transport().attempts().len(), 1);
    }

    #[test]
    fn pair_is_not_confused_by_concatenation() {
        let n = Notifier::new(FakeTransport::default());
        n.notify("ab", "c").unwrap();
        n.notify("a", "bc").unwrap();
        assert_eq!(n.sent_count(), 2);
    }

    #[test]
    fn retries_once_after_failure() {
        let n = Notifier::new(FakeTransport::failing(&[false, true]));
        n.notify("ops", "disk full").unwrap();
        assert_eq!(n.transport().attempts().len(), 2);
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn reports_failure_after_two_attempts() {
        let n = Notifier::new(FakeTransport::failing(&[false, false]));
        let err = n.notify("ops", "disk full").unwrap_err();
        assert_eq!(err.reason, "down");
        assert_eq!(n.transport().attempts().len(), 2);
        assert_eq!(n.sent_count(), 0);
    }

    #[test]
    fn failed_pair_is_tried_again_later() {
        let n = Notifier::new(FakeTransport::failing(&[false, false]));
        assert!(n.notify("ops", "disk full").is_err());
        n.notify("ops", "disk full").unwrap();
        assert_eq!(n.transport().attempts().len(), 3);
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn concurrent_duplicates_are_delivered_once() {
        let n = Notifier::new(FakeTransport {
            delay: Duration::from_millis(20),
            ..FakeTransport::default()
        });
        thread::scope(|s| {
            for _ in 0..16 {
                s.spawn(|| n.notify("ops", "disk full").unwrap());
            }
        });
        assert_eq!(n.sent_count(), 1);
        assert_eq!(n.transport().attempts().len(), 1);
    }

    #[test]
    fn concurrent_distinct_messages_all_delivered() {
        let n = Arc::new(Notifier::new(FakeTransport::default()));
        let handles: Vec<_> = (0..8)
            .map(|t| {
                let n = Arc::clone(&n);
                thread::spawn(move || {
                    for i in 0..50 {
                        n.notify("ops", &format!("alert {t}-{i}")).unwrap();
                        // Every thread also sends a shared set of duplicates.
                        n.notify("ops", &format!("shared {i}")).unwrap();
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(n.sent_count(), 8 * 50 + 50);
        assert_eq!(n.transport().attempts().len(), 8 * 50 + 50);
    }

    #[test]
    fn different_pairs_send_in_parallel() {
        struct Gate(AtomicUsize);
        impl Transport for Gate {
            fn send(&self, _: &str, _: &str) -> Result<(), TransportError> {
                // Wait until both senders are inside `send` at once.
                self.0.fetch_add(1, Ordering::SeqCst);
                for _ in 0..1000 {
                    if self.0.load(Ordering::SeqCst) >= 2 {
                        return Ok(());
                    }
                    thread::sleep(Duration::from_millis(1));
                }
                Err(TransportError { reason: "sends were serialized".into() })
            }
        }
        let n = Notifier::new(Gate(AtomicUsize::new(0)));
        thread::scope(|s| {
            let a = s.spawn(|| n.notify("ops", "a"));
            let b = s.spawn(|| n.notify("ops", "b"));
            a.join().unwrap().unwrap();
            b.join().unwrap().unwrap();
        });
        assert_eq!(n.sent_count(), 2);
    }

    #[test]
    fn panicking_transport_does_not_block_other_callers() {
        struct PanicOnce(AtomicUsize);
        impl Transport for PanicOnce {
            fn send(&self, _: &str, _: &str) -> Result<(), TransportError> {
                if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
                    panic!("transport bug");
                }
                Ok(())
            }
        }
        let n = Notifier::new(PanicOnce(AtomicUsize::new(0)));
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| n.notify("ops", "x")));
        assert!(r.is_err());
        n.notify("ops", "x").unwrap();
        assert_eq!(n.sent_count(), 1);
    }
}
