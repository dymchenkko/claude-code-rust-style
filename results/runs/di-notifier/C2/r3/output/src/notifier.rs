//! De-duplicating, retrying delivery on top of a [`Transport`].

use std::backtrace::Backtrace;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use crate::transport::{Transport, TransportError};

/// How many times a message is attempted in total (the first try plus one retry).
const MAX_ATTEMPTS: usize = 2;

type Key = (String, String);

/// Delivery state of one `(recipient, message)` pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    /// A thread is currently sending this pair.
    InFlight,
    /// This pair was delivered successfully.
    Delivered,
}

#[derive(Debug, Default)]
struct State {
    entries: HashMap<Key, Status>,
    delivered: usize,
}

/// Sends alerts through a [`Transport`], skipping duplicates and retrying failures once.
///
/// A `(recipient, message)` pair that was already delivered by this notifier is not sent
/// again; [`notify`](Self::notify) returns `Ok(())` for it straight away. If several threads
/// notify the same pair at the same time, only one of them talks to the transport; the
/// others wait for its outcome. Different pairs are sent concurrently.
///
/// `Notifier` is `Send + Sync`; share it between threads with `&Notifier` or `Arc<Notifier>`.
///
/// Delivered pairs are remembered for the lifetime of the notifier, so memory use grows
/// with the number of distinct alerts sent.
///
/// # Examples
///
/// ```
/// use notifier::Notifier;
/// use notifier::transport::{Transport, TransportError};
///
/// struct Discard;
///
/// impl Transport for Discard {
///     fn send(&self, _recipient: &str, _message: &str) -> Result<(), TransportError> {
///         Ok(())
///     }
/// }
///
/// let notifier = Notifier::new(Discard);
///
/// std::thread::scope(|s| {
///     for _ in 0..4 {
///         s.spawn(|| notifier.notify("oncall", "db down"));
///     }
/// });
///
/// assert_eq!(notifier.sent_count(), 1);
/// ```
pub struct Notifier<T> {
    transport: T,
    state: Mutex<State>,
    /// Signalled whenever an in-flight pair finishes.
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
    /// Returns `Ok(())` without sending if this pair was already delivered by this
    /// notifier. If the transport fails, the send is retried once.
    ///
    /// This call blocks while the transport sends, and while another thread is sending
    /// the same pair.
    ///
    /// # Errors
    ///
    /// Returns [`NotifyError`] if both the first attempt and the retry fail. The pair is
    /// not recorded as delivered, so a later call will try again.
    pub fn notify(&self, recipient: &str, message: &str) -> Result<(), NotifyError> {
        let key = (recipient.to_owned(), message.to_owned());

        let mut state = self.lock_state();
        loop {
            match state.entries.get(&key) {
                Some(Status::Delivered) => return Ok(()),
                Some(Status::InFlight) => {
                    state = self
                        .finished
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
                None => break,
            }
        }
        state.entries.insert(key.clone(), Status::InFlight);
        drop(state);

        // Resolves the in-flight entry even if the transport panics, so waiters never hang.
        let mut claim = InFlight {
            notifier: self,
            key: Some(key),
            delivered: false,
        };
        let result = self.send_with_retry(recipient, message);
        claim.delivered = result.is_ok();
        drop(claim);

        result.map_err(NotifyError::new)
    }

    /// Returns the number of messages actually delivered by the transport.
    ///
    /// Skipped duplicates are not counted.
    #[must_use]
    pub fn sent_count(&self) -> usize {
        self.lock_state().delivered
    }

    /// Returns a reference to the underlying transport.
    #[must_use]
    pub fn transport(&self) -> &T {
        &self.transport
    }

    fn send_with_retry(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        let mut attempt = 1;
        loop {
            match self.transport.send(recipient, message) {
                Ok(()) => return Ok(()),
                Err(e) if attempt >= MAX_ATTEMPTS => return Err(e),
                Err(_) => attempt += 1,
            }
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, State> {
        // The state is only mutated in small, non-panicking critical sections, so it is
        // consistent even if a thread panicked while holding the lock.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<T> fmt::Debug for Notifier<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Recipients and message contents are deliberately not printed.
        let delivered = self
            .state
            .lock()
            .map_or_else(|e| e.into_inner().delivered, |s| s.delivered);
        f.debug_struct("Notifier")
            .field("sent_count", &delivered)
            .finish_non_exhaustive()
    }
}

/// Marks a pair as in flight; on drop, records the outcome and wakes waiters.
struct InFlight<'a, T: Transport> {
    notifier: &'a Notifier<T>,
    key: Option<Key>,
    delivered: bool,
}

impl<T: Transport> Drop for InFlight<'_, T> {
    fn drop(&mut self) {
        let Some(key) = self.key.take() else { return };
        let mut state = self.notifier.lock_state();
        if self.delivered {
            state.entries.insert(key, Status::Delivered);
            state.delivered += 1;
        } else {
            state.entries.remove(&key);
        }
        drop(state);
        self.notifier.finished.notify_all();
    }
}

/// A message could not be delivered, even after retrying.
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

    /// Returns the transport error from the last attempt.
    #[must_use]
    pub fn transport_error(&self) -> &TransportError {
        &self.source
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// Only populated when backtraces are enabled, e.g. via `RUST_BACKTRACE=1`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for NotifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "notification failed after {MAX_ATTEMPTS} attempts: {}",
            self.source
        )
    }
}

impl std::error::Error for NotifyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;
    use std::time::Duration;

    /// Records every send attempt; fails according to a script, then succeeds.
    #[derive(Default)]
    struct Mock {
        calls: Mutex<Vec<Key>>,
        failures: Mutex<VecDeque<bool>>,
        delay: Option<Duration>,
    }

    impl Mock {
        /// Each `true` in `script` makes the corresponding attempt fail.
        fn scripted(script: &[bool]) -> Self {
            Self {
                failures: Mutex::new(script.iter().copied().collect()),
                ..Self::default()
            }
        }

        fn calls(&self) -> usize {
            self.calls.lock().unwrap().len()
        }
    }

    impl Transport for Mock {
        fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
            self.calls
                .lock()
                .unwrap()
                .push((recipient.to_owned(), message.to_owned()));
            if let Some(d) = self.delay {
                thread::sleep(d);
            }
            if self.failures.lock().unwrap().pop_front().unwrap_or(false) {
                Err(TransportError {
                    reason: "boom".into(),
                })
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn notifier_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Notifier<Mock>>();
        assert_send_sync::<NotifyError>();
    }

    #[test]
    fn delivers_and_counts() {
        let n = Notifier::new(Mock::default());
        n.notify("a", "x").unwrap();
        n.notify("b", "x").unwrap();
        n.notify("a", "y").unwrap();
        assert_eq!(n.sent_count(), 3);
        assert_eq!(n.transport().calls(), 3);
    }

    #[test]
    fn duplicate_is_skipped_and_succeeds() {
        let n = Notifier::new(Mock::default());
        n.notify("a", "x").unwrap();
        n.notify("a", "x").unwrap();
        assert_eq!(n.sent_count(), 1);
        assert_eq!(n.transport().calls(), 1);
    }

    #[test]
    fn pair_is_not_confused_by_concatenation() {
        let n = Notifier::new(Mock::default());
        n.notify("ab", "c").unwrap();
        n.notify("a", "bc").unwrap();
        assert_eq!(n.sent_count(), 2);
    }

    #[test]
    fn retries_once_after_failure() {
        let n = Notifier::new(Mock::scripted(&[true]));
        n.notify("a", "x").unwrap();
        assert_eq!(n.transport().calls(), 2);
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn reports_error_when_retry_fails() {
        let n = Notifier::new(Mock::scripted(&[true, true]));
        let err = n.notify("a", "x").unwrap_err();
        assert_eq!(err.transport_error().reason, "boom");
        assert!(err.to_string().contains("boom"));
        assert!(std::error::Error::source(&err).is_some());
        assert_eq!(n.transport().calls(), 2);
        assert_eq!(n.sent_count(), 0);
    }

    #[test]
    fn failed_pair_is_sent_again_later() {
        let n = Notifier::new(Mock::scripted(&[true, true]));
        n.notify("a", "x").unwrap_err();
        n.notify("a", "x").unwrap();
        assert_eq!(n.transport().calls(), 3);
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn concurrent_same_pair_is_sent_once() {
        const THREADS: usize = 16;
        let n = Notifier::new(Mock {
            delay: Some(Duration::from_millis(20)),
            ..Mock::default()
        });
        let barrier = Barrier::new(THREADS);
        thread::scope(|s| {
            for _ in 0..THREADS {
                s.spawn(|| {
                    barrier.wait();
                    n.notify("oncall", "db down").unwrap();
                });
            }
        });
        assert_eq!(n.transport().calls(), 1);
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn concurrent_waiter_takes_over_after_failure() {
        // First sender fails both attempts; a waiting thread must then send itself.
        let n = Notifier::new(Mock {
            failures: Mutex::new(VecDeque::from([true, true])),
            delay: Some(Duration::from_millis(20)),
            ..Mock::default()
        });
        let barrier = Barrier::new(2);
        let results: Vec<_> = thread::scope(|s| {
            let handles: Vec<_> = (0..2)
                .map(|_| {
                    s.spawn(|| {
                        barrier.wait();
                        n.notify("a", "x")
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert_eq!(n.transport().calls(), 3);
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn concurrent_distinct_pairs_are_all_sent() {
        let n = Notifier::new(Mock::default());
        thread::scope(|s| {
            for t in 0..8 {
                let n = &n;
                s.spawn(move || {
                    for i in 0..50 {
                        n.notify(&format!("r{t}"), &format!("m{i}")).unwrap();
                        n.notify(&format!("r{t}"), &format!("m{i}")).unwrap();
                    }
                });
            }
        });
        assert_eq!(n.sent_count(), 400);
        assert_eq!(n.transport().calls(), 400);
    }

    #[test]
    fn transport_panic_does_not_wedge_the_pair() {
        struct PanicOnce(AtomicUsize);
        impl Transport for PanicOnce {
            fn send(&self, _: &str, _: &str) -> Result<(), TransportError> {
                assert!(self.0.fetch_add(1, Ordering::SeqCst) != 0, "transport panic");
                Ok(())
            }
        }

        let n = Notifier::new(PanicOnce(AtomicUsize::new(0)));
        let panicked = catch_unwind(AssertUnwindSafe(|| n.notify("a", "x")));
        assert!(panicked.is_err());
        n.notify("a", "x").unwrap();
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn debug_does_not_leak_contents() {
        let n = Notifier::new(Mock::default());
        n.notify("secret-recipient", "secret-message").unwrap();
        let s = format!("{n:?}");
        assert!(s.contains("sent_count: 1"));
        assert!(!s.contains("secret"));
    }
}
