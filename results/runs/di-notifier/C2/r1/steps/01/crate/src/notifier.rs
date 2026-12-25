//! De-duplicating, retrying delivery on top of a [`Transport`].

use std::backtrace::Backtrace;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use crate::transport::{Transport, TransportError};

/// A (recipient, message) pair, used as the de-duplication key.
type Key = (String, String);

/// Delivery state of a (recipient, message) pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Delivery {
    /// A thread is currently sending this pair; others wait for its outcome.
    InFlight,
    /// The pair was delivered; further requests are skipped.
    Delivered,
}

#[derive(Debug, Default)]
struct State {
    /// Pairs that are in flight or delivered. Pairs whose delivery failed are absent.
    deliveries: HashMap<Key, Delivery>,
    /// Number of messages actually delivered by the transport.
    sent: usize,
}

/// Sends alerts through a [`Transport`], skipping duplicates and retrying failures once.
///
/// A `Notifier` remembers every (recipient, message) pair it has delivered successfully and
/// never sends the same pair twice. A failed delivery is retried once immediately; if the retry
/// also fails, the error is returned and the pair is *not* remembered, so a later call will try
/// again.
///
/// `Notifier` is [`Send`] and [`Sync`]: share it between threads with a reference (for example
/// via [`std::thread::scope`]) or an [`Arc`](std::sync::Arc). When several threads ask for the
/// same pair at the same time, only one of them talks to the transport; the others wait for its
/// outcome. Different pairs are sent concurrently.
///
/// The set of delivered pairs grows with every distinct pair sent and is never pruned, so memory
/// use is proportional to the number of distinct alerts sent over the notifier's lifetime.
///
/// # Examples
///
/// ```
/// use notifier::Notifier;
/// use notifier::transport::{Transport, TransportError};
///
/// struct Stdout;
///
/// impl Transport for Stdout {
///     fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
///         println!("to {recipient}: {message}");
///         Ok(())
///     }
/// }
///
/// let notifier = Notifier::new(Stdout);
/// notifier.notify("oncall@example.com", "disk full")?;
/// notifier.notify("oncall@example.com", "disk full")?; // skipped, already delivered
/// assert_eq!(notifier.sent_count(), 1);
/// # Ok::<(), notifier::NotifyError>(())
/// ```
pub struct Notifier<T> {
    transport: T,
    state: Mutex<State>,
    /// Signalled whenever an in-flight delivery finishes, successfully or not.
    finished: Condvar,
}

impl<T: Transport> Notifier<T> {
    /// Creates a notifier that delivers through `transport`.
    #[must_use]
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            state: Mutex::new(State::default()),
            finished: Condvar::new(),
        }
    }

    /// Sends `message` to `recipient`.
    ///
    /// If this notifier has already delivered the same `message` to the same `recipient`, nothing
    /// is sent and `Ok(())` is returned. If another thread is currently sending the same pair,
    /// this call blocks until that attempt finishes, then either returns `Ok(())` (it succeeded)
    /// or makes its own attempt (it failed).
    ///
    /// A failed send is retried once before giving up.
    ///
    /// # Errors
    ///
    /// Returns a [`NotifyError`] if the transport fails on both the initial attempt and the
    /// retry. The pair is not recorded as delivered, so a later call will try again.
    ///
    /// # Panics
    ///
    /// Propagates any panic raised by the transport. Such a panic does not leave the pair stuck:
    /// waiting and future callers will attempt it again.
    pub fn notify(
        &self,
        recipient: impl AsRef<str>,
        message: impl AsRef<str>,
    ) -> Result<(), NotifyError> {
        let recipient = recipient.as_ref();
        let message = message.as_ref();
        let key: Key = (recipient.to_owned(), message.to_owned());

        let Some(claim) = self.claim(key) else {
            return Ok(());
        };

        match self.send_with_retry(recipient, message) {
            Ok(()) => {
                claim.complete();
                Ok(())
            }
            // Dropping the claim releases the pair so it can be tried again.
            Err(source) => Err(NotifyError::new(source)),
        }
    }

    /// Returns the number of messages actually delivered by the transport.
    ///
    /// Skipped duplicates and failed deliveries are not counted.
    #[must_use]
    pub fn sent_count(&self) -> usize {
        self.lock().sent
    }

    /// Marks `key` as in flight for the calling thread, or returns `None` if it was already
    /// delivered. Waits while another thread has the pair in flight.
    fn claim(&self, key: Key) -> Option<Claim<'_, T>> {
        let mut state = self.lock();
        loop {
            match state.deliveries.get(&key) {
                Some(Delivery::Delivered) => return None,
                Some(Delivery::InFlight) => {
                    state = self
                        .finished
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
                None => {
                    state.deliveries.insert(key.clone(), Delivery::InFlight);
                    return Some(Claim {
                        notifier: self,
                        key: Some(key),
                    });
                }
            }
        }
    }

    fn send_with_retry(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        self.transport
            .send(recipient, message)
            .or_else(|_first| self.transport.send(recipient, message))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // The state is only mutated in small sections that cannot panic halfway through, so a
        // poisoned lock still guards consistent data.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<T> fmt::Debug for Notifier<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sent = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .sent;
        f.debug_struct("Notifier")
            .field("sent_count", &sent)
            .finish_non_exhaustive()
    }
}

/// Exclusive right to send one (recipient, message) pair.
///
/// Dropping it without calling [`Claim::complete`] (on failure or panic) removes the pair from
/// the in-flight set so that waiting and future callers can try again.
struct Claim<'a, T> {
    notifier: &'a Notifier<T>,
    key: Option<Key>,
}

impl<T> Claim<'_, T> {
    fn complete(mut self) {
        if let Some(key) = self.key.take() {
            self.finish(key, true);
        }
    }

    fn finish(&self, key: Key, delivered: bool) {
        let mut state = self
            .notifier
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if delivered {
            state.deliveries.insert(key, Delivery::Delivered);
            state.sent += 1;
        } else {
            state.deliveries.remove(&key);
        }
        drop(state);
        self.notifier.finished.notify_all();
    }
}

impl<T> Drop for Claim<'_, T> {
    fn drop(&mut self) {
        if let Some(key) = self.key.take() {
            self.finish(key, false);
        }
    }
}

/// A notification could not be delivered, even after a retry.
#[derive(Debug)]
pub struct NotifyError {
    source: TransportError,
    backtrace: Backtrace,
}

impl NotifyError {
    fn new(source: TransportError) -> Self {
        Self {
            source,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the transport error from the final (retry) attempt.
    #[must_use]
    pub fn transport_error(&self) -> &TransportError {
        &self.source
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// Captured only if enabled via `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for NotifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "notification not delivered after retry: {}", self.source)
    }
}

impl std::error::Error for NotifyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::Duration;

    use super::*;

    fn err(reason: &str) -> TransportError {
        TransportError {
            reason: reason.to_owned(),
        }
    }

    /// Records every call and replays scripted results (defaulting to success).
    #[derive(Default)]
    struct Scripted {
        script: Mutex<VecDeque<Result<(), TransportError>>>,
        calls: Mutex<Vec<(String, String)>>,
        delay: Duration,
    }

    impl Scripted {
        fn with_script(results: impl IntoIterator<Item = Result<(), TransportError>>) -> Self {
            Self {
                script: Mutex::new(results.into_iter().collect()),
                ..Self::default()
            }
        }

        fn calls(&self) -> Vec<(String, String)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Transport for Scripted {
        fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
            self.calls
                .lock()
                .unwrap()
                .push((recipient.to_owned(), message.to_owned()));
            thread::sleep(self.delay);
            self.script.lock().unwrap().pop_front().unwrap_or(Ok(()))
        }
    }

    // Lets tests inspect the transport after handing it to the notifier.
    impl Transport for Arc<Scripted> {
        fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
            (**self).send(recipient, message)
        }
    }

    fn pair(r: &str, m: &str) -> (String, String) {
        (r.to_owned(), m.to_owned())
    }

    #[test]
    fn notifier_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Notifier<Scripted>>();
        assert_send_sync::<NotifyError>();
    }

    #[test]
    fn delivers_message() {
        let transport = Arc::new(Scripted::default());
        let notifier = Notifier::new(Arc::clone(&transport));

        notifier.notify("alice", "disk full").unwrap();

        assert_eq!(transport.calls(), vec![pair("alice", "disk full")]);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn accepts_owned_strings() {
        let notifier = Notifier::new(Scripted::default());
        notifier
            .notify(String::from("alice"), String::from("disk full"))
            .unwrap();
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn skips_already_delivered_pair() {
        let transport = Arc::new(Scripted::default());
        let notifier = Notifier::new(Arc::clone(&transport));

        notifier.notify("alice", "disk full").unwrap();
        notifier.notify("alice", "disk full").unwrap();

        assert_eq!(transport.calls().len(), 1);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn distinct_pairs_are_not_duplicates() {
        let transport = Arc::new(Scripted::default());
        let notifier = Notifier::new(Arc::clone(&transport));

        notifier.notify("alice", "disk full").unwrap();
        notifier.notify("bob", "disk full").unwrap();
        notifier.notify("alice", "cpu hot").unwrap();

        assert_eq!(transport.calls().len(), 3);
        assert_eq!(notifier.sent_count(), 3);
    }

    #[test]
    fn key_is_not_ambiguous_under_concatenation() {
        let notifier = Notifier::new(Scripted::default());
        notifier.notify("ab", "c").unwrap();
        notifier.notify("a", "bc").unwrap();
        assert_eq!(notifier.sent_count(), 2);
    }

    #[test]
    fn retries_once_after_failure() {
        let transport = Arc::new(Scripted::with_script([Err(err("timeout"))]));
        let notifier = Notifier::new(Arc::clone(&transport));

        notifier.notify("alice", "disk full").unwrap();

        assert_eq!(transport.calls(), vec![pair("alice", "disk full"); 2]);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn reports_failure_when_retry_fails() {
        let transport = Arc::new(Scripted::with_script([
            Err(err("first")),
            Err(err("second")),
        ]));
        let notifier = Notifier::new(Arc::clone(&transport));

        let error = notifier.notify("alice", "disk full").unwrap_err();

        assert_eq!(error.transport_error(), &err("second"));
        assert!(error.to_string().contains("second"));
        assert!(std::error::Error::source(&error).is_some());
        assert_eq!(transport.calls().len(), 2, "exactly one retry");
        assert_eq!(notifier.sent_count(), 0);
    }

    #[test]
    fn failed_pair_is_attempted_again_later() {
        let transport = Arc::new(Scripted::with_script([Err(err("a")), Err(err("b"))]));
        let notifier = Notifier::new(Arc::clone(&transport));

        notifier.notify("alice", "disk full").unwrap_err();
        notifier.notify("alice", "disk full").unwrap();
        notifier.notify("alice", "disk full").unwrap();

        assert_eq!(transport.calls().len(), 3);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn concurrent_duplicates_are_sent_once() {
        const THREADS: usize = 16;
        let transport = Arc::new(Scripted {
            delay: Duration::from_millis(20),
            ..Scripted::default()
        });
        let notifier = Notifier::new(Arc::clone(&transport));
        let barrier = Barrier::new(THREADS);

        thread::scope(|s| {
            for _ in 0..THREADS {
                s.spawn(|| {
                    barrier.wait();
                    notifier.notify("alice", "disk full").unwrap();
                });
            }
        });

        assert_eq!(transport.calls().len(), 1);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn concurrent_distinct_pairs_are_all_sent() {
        const THREADS: usize = 16;
        const PER_THREAD: usize = 50;
        let transport = Arc::new(Scripted::default());
        let notifier = Notifier::new(Arc::clone(&transport));

        thread::scope(|s| {
            for t in 0..THREADS {
                let notifier = &notifier;
                s.spawn(move || {
                    for i in 0..PER_THREAD {
                        notifier
                            .notify(format!("user{t}"), format!("alert {i}"))
                            .unwrap();
                        // Every thread also hits a shared pair.
                        notifier.notify("shared", format!("alert {i}")).unwrap();
                    }
                });
            }
        });

        let expected = THREADS * PER_THREAD + PER_THREAD;
        assert_eq!(notifier.sent_count(), expected);
        assert_eq!(transport.calls().len(), expected);
    }

    #[test]
    fn waiter_takes_over_after_in_flight_failure() {
        // First thread fails both attempts; the waiting thread must then send it itself.
        let transport = Arc::new(Scripted {
            script: Mutex::new([Err(err("a")), Err(err("b"))].into()),
            delay: Duration::from_millis(20),
            ..Scripted::default()
        });
        let notifier = Notifier::new(Arc::clone(&transport));
        let barrier = Barrier::new(2);

        let results: Vec<bool> = thread::scope(|s| {
            let handles: Vec<_> = (0..2)
                .map(|_| {
                    s.spawn(|| {
                        barrier.wait();
                        notifier.notify("alice", "disk full").is_ok()
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });

        assert_eq!(results.iter().filter(|ok| **ok).count(), 1);
        assert_eq!(transport.calls().len(), 3);
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn transport_panic_does_not_wedge_the_pair() {
        struct PanicOnce(Mutex<bool>);

        impl Transport for PanicOnce {
            fn send(&self, _: &str, _: &str) -> Result<(), TransportError> {
                let mut panicked = self.0.lock().unwrap();
                if !*panicked {
                    *panicked = true;
                    drop(panicked);
                    panic!("transport bug");
                }
                Ok(())
            }
        }

        let notifier = Notifier::new(PanicOnce(Mutex::new(false)));
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            notifier.notify("alice", "disk full")
        }));
        assert!(outcome.is_err());

        notifier.notify("alice", "disk full").unwrap();
        assert_eq!(notifier.sent_count(), 1);
    }

    #[test]
    fn debug_does_not_require_debug_transport() {
        let notifier = Notifier::new(Scripted::default());
        assert!(format!("{notifier:?}").contains("sent_count: 0"));
    }
}
