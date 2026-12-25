//! Deduplicating, retrying delivery of alerts over a [`Transport`].

use std::collections::HashSet;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use crate::transport::{Transport, TransportError};

/// A `(recipient, message)` pair.
type Key = (String, String);

/// Sends alerts through a [`Transport`], skipping duplicates and retrying
/// failed deliveries once.
///
/// A `Notifier` is `Sync` and can be shared between threads (for example via
/// `Arc`). Concurrent calls to [`Notifier::notify`] with the same recipient
/// and message never deliver that message twice: later callers wait for the
/// in-progress attempt and only send themselves if it failed.
///
/// # Example
///
/// ```
/// use notifier::Notifier;
/// use notifier::transport::{Transport, TransportError};
///
/// struct StdoutTransport;
///
/// impl Transport for StdoutTransport {
///     fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
///         println!("to {recipient}: {message}");
///         Ok(())
///     }
/// }
///
/// let notifier = Notifier::new(StdoutTransport);
/// notifier.notify("oncall", "disk full").unwrap();
/// notifier.notify("oncall", "disk full").unwrap(); // Skipped.
/// assert_eq!(notifier.sent_count(), 1);
/// ```
pub struct Notifier<T: Transport> {
    transport: T,
    state: Mutex<State>,
    /// Signalled whenever an entry leaves `State::in_flight`.
    in_flight_done: Condvar,
}

#[derive(Default)]
struct State {
    /// Pairs that have been delivered successfully.
    sent: HashSet<Key>,
    /// Pairs some thread is currently trying to deliver.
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
    /// Returns `Ok(())` immediately if this notifier has already delivered the
    /// same message to the same recipient. Otherwise sends it, retrying once if
    /// the transport fails.
    ///
    /// # Errors
    ///
    /// Returns the transport's error from the retry if both attempts fail.
    pub fn notify(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        let key: Key = (recipient.to_owned(), message.to_owned());

        let mut state = self.lock_state();
        loop {
            if state.sent.contains(&key) {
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
        // Don't hold the lock across the (potentially slow) transport call.
        drop(state);

        let mut claim = InFlightClaim {
            notifier: self,
            key: Some(key),
            delivered: false,
        };
        let result = self
            .transport
            .send(recipient, message)
            .or_else(|_| self.transport.send(recipient, message));
        claim.delivered = result.is_ok();
        result
    }

    /// Returns the number of messages actually delivered by the transport.
    ///
    /// Skipped duplicates are not counted.
    pub fn sent_count(&self) -> usize {
        self.lock_state().sent.len()
    }

    fn lock_state(&self) -> MutexGuard<'_, State> {
        // The state is never left inconsistent by a panic, so recover from
        // poisoning rather than propagating it.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Releases an in-flight claim when dropped, including if the transport
/// panics, so that waiting threads are never stuck.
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
            state.sent.insert(key);
        }
        drop(state);
        self.notifier.in_flight_done.notify_all();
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

    /// A transport that records calls and fails according to a script.
    #[derive(Default)]
    struct FakeTransport {
        /// Outcomes for successive calls; once exhausted, calls succeed.
        script: Mutex<VecDeque<bool>>,
        calls: AtomicUsize,
        delivered: Mutex<Vec<Key>>,
        delay: Duration,
    }

    impl FakeTransport {
        fn with_script(outcomes: &[bool]) -> Self {
            Self {
                script: Mutex::new(outcomes.iter().copied().collect()),
                ..Self::default()
            }
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl Transport for FakeTransport {
        fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            thread::sleep(self.delay);
            let ok = self.script.lock().unwrap().pop_front().unwrap_or(true);
            if ok {
                self.delivered
                    .lock()
                    .unwrap()
                    .push((recipient.to_owned(), message.to_owned()));
                Ok(())
            } else {
                Err(TransportError {
                    reason: "unavailable".to_owned(),
                })
            }
        }
    }

    impl<T: Transport> Transport for Arc<T> {
        fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
            (**self).send(recipient, message)
        }
    }

    #[test]
    fn notify_delivers_message() {
        let transport = Arc::new(FakeTransport::default());
        let notifier = Notifier::new(Arc::clone(&transport));

        assert_eq!(notifier.notify("alice", "disk full"), Ok(()));

        assert_eq!(
            *transport.delivered.lock().unwrap(),
            vec![("alice".to_owned(), "disk full".to_owned())]
        );
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn notify_skips_duplicate() {
        let transport = Arc::new(FakeTransport::default());
        let notifier = Notifier::new(Arc::clone(&transport));

        assert_eq!(notifier.notify("alice", "disk full"), Ok(()));
        assert_eq!(notifier.notify("alice", "disk full"), Ok(()));

        assert_eq!(transport.calls(), 1);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn notify_distinguishes_recipient_and_message() {
        let transport = Arc::new(FakeTransport::default());
        let notifier = Notifier::new(Arc::clone(&transport));

        notifier.notify("alice", "disk full").unwrap();
        notifier.notify("bob", "disk full").unwrap();
        notifier.notify("alice", "cpu hot").unwrap();

        assert_eq!(transport.calls(), 3);
        assert_eq!(notifier.sent_count(), 3);
    }

    #[test]
    fn notify_does_not_confuse_pairs_that_concatenate_equally() {
        let transport = Arc::new(FakeTransport::default());
        let notifier = Notifier::new(Arc::clone(&transport));

        notifier.notify("ab", "c").unwrap();
        notifier.notify("a", "bc").unwrap();

        assert_eq!(notifier.sent_count(), 2);
    }

    #[test]
    fn notify_retries_once_after_failure() {
        let transport = Arc::new(FakeTransport::with_script(&[false, true]));
        let notifier = Notifier::new(Arc::clone(&transport));

        assert_eq!(notifier.notify("alice", "disk full"), Ok(()));

        assert_eq!(transport.calls(), 2);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn notify_reports_failure_when_retry_fails() {
        let transport = Arc::new(FakeTransport::with_script(&[false, false]));
        let notifier = Notifier::new(Arc::clone(&transport));

        let result = notifier.notify("alice", "disk full");

        assert_eq!(
            result,
            Err(TransportError {
                reason: "unavailable".to_owned()
            })
        );
        assert_eq!(transport.calls(), 2);
        assert_eq!(notifier.sent_count(), 0);
    }

    #[test]
    fn notify_resends_after_earlier_failure() {
        let transport = Arc::new(FakeTransport::with_script(&[false, false]));
        let notifier = Notifier::new(Arc::clone(&transport));

        assert!(notifier.notify("alice", "disk full").is_err());
        assert_eq!(notifier.notify("alice", "disk full"), Ok(()));

        assert_eq!(transport.calls(), 3);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn notify_from_many_threads_delivers_each_pair_once() {
        const THREADS: usize = 16;
        let transport = Arc::new(FakeTransport {
            delay: Duration::from_millis(5),
            ..FakeTransport::default()
        });
        let notifier = Arc::new(Notifier::new(Arc::clone(&transport)));

        let handles: Vec<_> = (0..THREADS)
            .map(|i| {
                let notifier = Arc::clone(&notifier);
                thread::spawn(move || {
                    // Every thread sends the shared alert plus one of its own.
                    notifier.notify("oncall", "outage").unwrap();
                    notifier.notify("oncall", &format!("alert {i}")).unwrap();
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }

        assert_eq!(transport.calls(), THREADS + 1);
        assert_eq!(notifier.sent_count(), THREADS + 1);
    }

    #[test]
    fn concurrent_duplicate_sends_if_in_flight_attempt_fails() {
        // The first claimant fails both attempts; the waiting thread must then
        // make its own attempt rather than report success.
        let transport = Arc::new(FakeTransport {
            script: Mutex::new([false, false].into_iter().collect()),
            delay: Duration::from_millis(20),
            ..FakeTransport::default()
        });
        let notifier = Arc::new(Notifier::new(Arc::clone(&transport)));

        let handles: Vec<_> = (0..2)
            .map(|_| {
                let notifier = Arc::clone(&notifier);
                thread::spawn(move || notifier.notify("oncall", "outage"))
            })
            .collect();
        let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();

        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert_eq!(results.iter().filter(|r| r.is_err()).count(), 1);
        assert_eq!(transport.calls(), 3);
        assert_eq!(notifier.sent_count(), 1);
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

        let notifier = Arc::new(Notifier::new(PanicOnce(AtomicUsize::new(0))));
        let panicking = {
            let notifier = Arc::clone(&notifier);
            thread::spawn(move || notifier.notify("oncall", "outage"))
        };
        assert!(panicking.join().is_err());

        assert_eq!(notifier.notify("oncall", "outage"), Ok(()));
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn notifier_is_send_and_sync() {
        fn assert_send_sync<S: Send + Sync>() {}
        assert_send_sync::<Notifier<FakeTransport>>();
    }
}
