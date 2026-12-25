//! Deduplicating, retrying delivery of alerts over a [`Transport`].

use std::collections::HashSet;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use crate::transport::{Transport, TransportError};

/// A (recipient, message) pair.
type Key = (String, String);

/// Sends messages through a [`Transport`], skipping duplicates and retrying
/// failures once.
///
/// A `Notifier` is `Sync` and can be shared across threads (for example with
/// [`std::sync::Arc`]). If several threads send the same (recipient, message)
/// pair at the same time, only one of them calls the transport; the others
/// wait for its outcome.
pub struct Notifier<T: Transport> {
    transport: T,
    state: Mutex<State>,
    /// Signalled whenever a key leaves `State::in_flight`.
    done: Condvar,
}

#[derive(Default)]
struct State {
    /// Pairs that were delivered successfully.
    delivered: HashSet<Key>,
    /// Pairs some thread is currently trying to deliver.
    in_flight: HashSet<Key>,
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
    /// Returns `Ok(())` without contacting the transport if this notifier has
    /// already delivered the same pair. Otherwise a failed send is retried
    /// once.
    ///
    /// # Errors
    ///
    /// Returns the transport's error if both the first attempt and the retry
    /// fail. The pair is not recorded as delivered, so a later call tries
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
                    .done
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            state.in_flight.insert(key.clone());
        }

        // Clears the in-flight marker even if the transport panics, so that
        // waiting threads are not blocked forever.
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
    /// Skipped duplicates and failed attempts are not counted.
    pub fn sent_count(&self) -> usize {
        self.lock_state().delivered.len()
    }

    fn lock_state(&self) -> MutexGuard<'_, State> {
        // The lock is never held while calling user code, so a poisoned
        // mutex still holds consistent state.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Releases a key claimed by [`Notifier::notify`] when dropped.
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
        self.notifier.done.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;
    use std::time::Duration;

    use super::*;

    /// A transport that returns scripted results, then succeeds.
    #[derive(Default)]
    struct FakeTransport {
        script: Mutex<VecDeque<Result<(), TransportError>>>,
        calls: Mutex<Vec<Key>>,
        delay: Duration,
    }

    impl FakeTransport {
        fn with_script(results: Vec<Result<(), TransportError>>) -> Self {
            Self {
                script: Mutex::new(results.into()),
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

    /// Lets tests inspect a transport after moving it into a notifier.
    impl<T: Transport> Transport for Arc<T> {
        fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
            (**self).send(recipient, message)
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

        assert_eq!(
            *transport.calls.lock().unwrap(),
            vec![("ops@example.com".to_owned(), "disk full".to_owned())]
        );
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn notify_skips_already_delivered_pair() {
        let transport = Arc::new(FakeTransport::default());
        let notifier = Notifier::new(Arc::clone(&transport));

        assert_eq!(notifier.notify("alice", "down"), Ok(()));
        assert_eq!(notifier.notify("alice", "down"), Ok(()));

        assert_eq!(transport.call_count(), 1);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn notify_sends_distinct_pairs() {
        let transport = Arc::new(FakeTransport::default());
        let notifier = Notifier::new(Arc::clone(&transport));

        notifier.notify("alice", "down").unwrap();
        notifier.notify("bob", "down").unwrap();
        notifier.notify("alice", "up").unwrap();

        assert_eq!(transport.call_count(), 3);
        assert_eq!(notifier.sent_count(), 3);
    }

    #[test]
    fn notify_retries_once_after_failure() {
        let transport = Arc::new(FakeTransport::with_script(vec![failure("timeout")]));
        let notifier = Notifier::new(Arc::clone(&transport));

        assert_eq!(notifier.notify("alice", "down"), Ok(()));

        assert_eq!(transport.call_count(), 2);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn notify_reports_error_when_retry_fails() {
        let transport = Arc::new(FakeTransport::with_script(vec![
            failure("timeout"),
            failure("refused"),
        ]));
        let notifier = Notifier::new(Arc::clone(&transport));

        assert_eq!(notifier.notify("alice", "down"), failure("refused"));

        assert_eq!(transport.call_count(), 2);
        assert_eq!(notifier.sent_count(), 0);
    }

    #[test]
    fn notify_tries_again_after_reported_failure() {
        let transport = Arc::new(FakeTransport::with_script(vec![
            failure("timeout"),
            failure("refused"),
        ]));
        let notifier = Notifier::new(Arc::clone(&transport));

        assert!(notifier.notify("alice", "down").is_err());
        assert_eq!(notifier.notify("alice", "down"), Ok(()));

        assert_eq!(transport.call_count(), 3);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn new_accepts_transport_by_value() {
        let notifier = Notifier::new(FakeTransport::default());

        notifier.notify("alice", "down").unwrap();

        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn concurrent_duplicates_are_sent_once() {
        let transport = Arc::new(FakeTransport {
            delay: Duration::from_millis(20),
            ..FakeTransport::default()
        });
        let notifier = Arc::new(Notifier::new(Arc::clone(&transport)));

        let handles: Vec<_> = (0..16)
            .map(|_| {
                let notifier = Arc::clone(&notifier);
                thread::spawn(move || notifier.notify("alice", "down"))
            })
            .collect();
        for handle in handles {
            assert_eq!(handle.join().unwrap(), Ok(()));
        }

        assert_eq!(transport.call_count(), 1);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn concurrent_distinct_messages_are_all_sent() {
        let transport = Arc::new(FakeTransport::default());
        let notifier = Arc::new(Notifier::new(Arc::clone(&transport)));

        let handles: Vec<_> = (0..8)
            .map(|t| {
                let notifier = Arc::clone(&notifier);
                thread::spawn(move || {
                    for i in 0..50 {
                        notifier.notify("ops", &format!("alert {t}-{i}")).unwrap();
                        // Every thread also races on a shared duplicate.
                        notifier.notify("ops", "shared").unwrap();
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }

        assert_eq!(transport.call_count(), 8 * 50 + 1);
        assert_eq!(notifier.sent_count(), 8 * 50 + 1);
    }

    #[test]
    fn distinct_pairs_are_sent_in_parallel() {
        /// Blocks each send until two sends are in progress at once.
        struct Rendezvous {
            active: AtomicUsize,
        }

        impl Transport for Rendezvous {
            fn send(&self, _: &str, _: &str) -> Result<(), TransportError> {
                self.active.fetch_add(1, Ordering::SeqCst);
                for _ in 0..1000 {
                    if self.active.load(Ordering::SeqCst) >= 2 {
                        return Ok(());
                    }
                    thread::sleep(Duration::from_millis(1));
                }
                failure("sends were serialized")
            }
        }

        let notifier = Arc::new(Notifier::new(Rendezvous {
            active: AtomicUsize::new(0),
        }));
        let other = Arc::clone(&notifier);
        let handle = thread::spawn(move || other.notify("bob", "down"));

        assert_eq!(notifier.notify("alice", "down"), Ok(()));
        assert_eq!(handle.join().unwrap(), Ok(()));
    }

    #[test]
    fn waiter_retries_after_concurrent_failure() {
        // The first thread fails twice; a thread waiting on the same pair must
        // then make its own attempt instead of reporting success.
        let transport = Arc::new(FakeTransport {
            script: Mutex::new(vec![failure("a"), failure("b")].into()),
            delay: Duration::from_millis(20),
            ..FakeTransport::default()
        });
        let notifier = Arc::new(Notifier::new(Arc::clone(&transport)));

        let results: Vec<_> = (0..2)
            .map(|_| {
                let notifier = Arc::clone(&notifier);
                thread::spawn(move || notifier.notify("alice", "down"))
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect();

        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert_eq!(transport.call_count(), 3);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn transport_panic_does_not_block_other_callers() {
        struct PanicsOnce {
            calls: AtomicUsize,
        }

        impl Transport for PanicsOnce {
            fn send(&self, _: &str, _: &str) -> Result<(), TransportError> {
                if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                    panic!("transport bug");
                }
                Ok(())
            }
        }

        let notifier = Arc::new(Notifier::new(PanicsOnce {
            calls: AtomicUsize::new(0),
        }));
        let other = Arc::clone(&notifier);
        assert!(
            thread::spawn(move || other.notify("alice", "down"))
                .join()
                .is_err()
        );

        assert_eq!(notifier.notify("alice", "down"), Ok(()));
        assert_eq!(notifier.sent_count(), 1);
    }
}
