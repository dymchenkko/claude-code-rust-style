//! Deduplicating, retrying delivery of alerts over a [`Transport`].

use std::collections::HashSet;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use crate::transport::{Transport, TransportError};

/// How many times a failed send is retried before the failure is reported.
const MAX_RETRIES: usize = 1;

/// A `(recipient, message)` pair.
type Key = (String, String);

/// Sends alerts through a [`Transport`], skipping duplicates and retrying
/// failures.
///
/// A `Notifier` is safe to share between threads (for example in an
/// [`Arc`](std::sync::Arc)). If several threads notify the same
/// `(recipient, message)` pair at once, only one of them talks to the
/// transport; the others wait for its outcome.
pub struct Notifier<T: Transport> {
    transport: T,
    state: Mutex<State>,
    /// Signalled whenever a pair leaves the in-flight set.
    in_flight_done: Condvar,
}

#[derive(Default)]
struct State {
    /// Pairs that have been delivered successfully.
    delivered: HashSet<Key>,
    /// Pairs that some thread is currently sending.
    in_flight: HashSet<Key>,
}

impl<T: Transport> Notifier<T> {
    /// Creates a notifier that delivers through `transport`.
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            state: Mutex::new(State::default()),
            in_flight_done: Condvar::new(),
        }
    }

    /// Sends `message` to `recipient`.
    ///
    /// If this notifier has already delivered the same pair, nothing is sent
    /// and `Ok(())` is returned. If the transport fails, the send is retried
    /// once.
    ///
    /// # Errors
    ///
    /// Returns the transport's error from the final attempt if every attempt
    /// fails. The pair is not recorded as delivered, so a later call will try
    /// again.
    pub fn notify(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        let key = (recipient.to_owned(), message.to_owned());
        {
            let mut state = self.lock_state();
            loop {
                if state.delivered.contains(&key) {
                    return Ok(());
                }
                if !state.in_flight.contains(&key) {
                    break;
                }
                state = self
                    .in_flight_done
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            state.in_flight.insert(key.clone());
        }

        // The guard clears the in-flight marker even if the transport panics,
        // so waiting threads are never stranded.
        let mut claim = InFlightClaim {
            notifier: self,
            key: Some(key),
            delivered: false,
        };
        let result = self.send_with_retry(recipient, message);
        claim.delivered = result.is_ok();
        drop(claim);
        result
    }

    /// Returns how many messages have actually been delivered.
    ///
    /// Skipped duplicates and failed sends are not counted.
    pub fn sent_count(&self) -> usize {
        self.lock_state().delivered.len()
    }

    fn send_with_retry(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        let mut result = self.transport.send(recipient, message);
        for _ in 0..MAX_RETRIES {
            if result.is_ok() {
                break;
            }
            result = self.transport.send(recipient, message);
        }
        result
    }

    fn lock_state(&self) -> MutexGuard<'_, State> {
        // The lock is never held across user code, so a poisoned lock still
        // guards consistent data.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Marks a pair as in flight for as long as it is alive.
struct InFlightClaim<'a, T: Transport> {
    notifier: &'a Notifier<T>,
    key: Option<Key>,
    delivered: bool,
}

impl<T: Transport> Drop for InFlightClaim<'_, T> {
    fn drop(&mut self) {
        let Some(key) = self.key.take() else {
            return;
        };
        let mut state = self.notifier.lock_state();
        state.in_flight.remove(&key);
        if self.delivered {
            state.delivered.insert(key);
        }
        drop(state);
        self.notifier.in_flight_done.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::VecDeque;
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::Duration;

    /// A transport that records calls and fails according to a script.
    #[derive(Default)]
    struct FakeTransport {
        /// Outcomes for successive calls; once empty, every call succeeds.
        script: Mutex<VecDeque<Result<(), TransportError>>>,
        calls: Mutex<Vec<Key>>,
        delay: Duration,
    }

    impl FakeTransport {
        fn with_script(outcomes: impl IntoIterator<Item = Result<(), TransportError>>) -> Self {
            Self {
                script: Mutex::new(outcomes.into_iter().collect()),
                ..Self::default()
            }
        }

        fn with_delay(delay: Duration) -> Self {
            Self {
                delay,
                ..Self::default()
            }
        }

        fn call_count(&self) -> usize {
            self.calls.lock().unwrap().len()
        }
    }

    impl Transport for FakeTransport {
        fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
            self.calls
                .lock()
                .unwrap()
                .push((recipient.to_owned(), message.to_owned()));
            thread::sleep(self.delay);
            self.script.lock().unwrap().pop_front().unwrap_or(Ok(()))
        }
    }

    impl Transport for Arc<FakeTransport> {
        fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
            self.as_ref().send(recipient, message)
        }
    }

    fn failure(reason: &str) -> Result<(), TransportError> {
        Err(TransportError {
            reason: reason.to_owned(),
        })
    }

    #[test]
    fn notify_delivers_message() {
        let transport = Arc::new(FakeTransport::default());
        let notifier = Notifier::new(Arc::clone(&transport));

        assert_eq!(notifier.notify("ops@example.com", "disk full"), Ok(()));

        assert_eq!(notifier.sent_count(), 1);
        assert_eq!(
            *transport.calls.lock().unwrap(),
            vec![("ops@example.com".to_owned(), "disk full".to_owned())]
        );
    }

    #[test]
    fn sent_count_starts_at_zero() {
        let notifier = Notifier::new(FakeTransport::default());
        assert_eq!(notifier.sent_count(), 0);
    }

    #[test]
    fn notify_skips_already_delivered_pair() {
        let transport = Arc::new(FakeTransport::default());
        let notifier = Notifier::new(Arc::clone(&transport));

        assert_eq!(notifier.notify("ops", "disk full"), Ok(()));
        assert_eq!(notifier.notify("ops", "disk full"), Ok(()));

        assert_eq!(transport.call_count(), 1);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn notify_sends_distinct_pairs() {
        let transport = Arc::new(FakeTransport::default());
        let notifier = Notifier::new(Arc::clone(&transport));

        notifier.notify("ops", "disk full").unwrap();
        notifier.notify("ops", "cpu hot").unwrap();
        notifier.notify("dev", "disk full").unwrap();

        assert_eq!(transport.call_count(), 3);
        assert_eq!(notifier.sent_count(), 3);
    }

    #[test]
    fn notify_retries_once_after_failure() {
        let transport = Arc::new(FakeTransport::with_script([failure("timeout")]));
        let notifier = Notifier::new(Arc::clone(&transport));

        assert_eq!(notifier.notify("ops", "disk full"), Ok(()));

        assert_eq!(transport.call_count(), 2);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn notify_reports_error_when_retry_fails() {
        let transport = Arc::new(FakeTransport::with_script([
            failure("first"),
            failure("second"),
        ]));
        let notifier = Notifier::new(Arc::clone(&transport));

        assert_eq!(notifier.notify("ops", "disk full"), failure("second"));

        assert_eq!(transport.call_count(), 2);
        assert_eq!(notifier.sent_count(), 0);
    }

    #[test]
    fn failed_pair_is_sent_again_later() {
        let transport = Arc::new(FakeTransport::with_script([
            failure("first"),
            failure("second"),
        ]));
        let notifier = Notifier::new(Arc::clone(&transport));

        assert!(notifier.notify("ops", "disk full").is_err());
        assert_eq!(notifier.notify("ops", "disk full"), Ok(()));

        assert_eq!(transport.call_count(), 3);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn concurrent_duplicates_are_sent_once() {
        const THREADS: usize = 16;
        let transport = Arc::new(FakeTransport::with_delay(Duration::from_millis(20)));
        let notifier = Arc::new(Notifier::new(Arc::clone(&transport)));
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
        for handle in handles {
            assert_eq!(handle.join().unwrap(), Ok(()));
        }

        assert_eq!(transport.call_count(), 1);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn concurrent_distinct_pairs_are_all_sent() {
        const THREADS: usize = 16;
        let transport = Arc::new(FakeTransport::with_delay(Duration::from_millis(5)));
        let notifier = Arc::new(Notifier::new(Arc::clone(&transport)));
        let barrier = Arc::new(Barrier::new(THREADS));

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
        for handle in handles {
            assert_eq!(handle.join().unwrap(), Ok(()));
        }

        assert_eq!(transport.call_count(), THREADS);
        assert_eq!(notifier.sent_count(), THREADS);
    }

    /// A transport that panics on its first call.
    struct PanickingOnceTransport {
        calls: Mutex<usize>,
    }

    impl Transport for PanickingOnceTransport {
        fn send(&self, _recipient: &str, _message: &str) -> Result<(), TransportError> {
            let mut calls = self.calls.lock().unwrap();
            *calls += 1;
            if *calls == 1 {
                drop(calls);
                panic!("transport exploded");
            }
            Ok(())
        }
    }

    #[test]
    fn transport_panic_does_not_block_later_sends() {
        let notifier = Arc::new(Notifier::new(PanickingOnceTransport {
            calls: Mutex::new(0),
        }));

        let panicking = Arc::clone(&notifier);
        let outcome = thread::spawn(move || panicking.notify("ops", "disk full")).join();
        assert!(outcome.is_err());

        assert_eq!(notifier.notify("ops", "disk full"), Ok(()));
        assert_eq!(notifier.sent_count(), 1);
    }
}
