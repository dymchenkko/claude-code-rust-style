//! De-duplicating, retrying delivery on top of a [`Transport`].

use std::backtrace::Backtrace;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use crate::transport::{Transport, TransportError};

type Key = (String, String);

/// Delivery state of a (recipient, message) pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// A thread is currently delivering this pair.
    InFlight,
    /// This pair was delivered successfully.
    Sent,
}

/// Sends alerts through a [`Transport`], skipping duplicates and retrying once on failure.
///
/// A `Notifier` remembers every (recipient, message) pair it delivered
/// successfully; sending the same pair again is a no-op that reports success.
/// If the transport fails, the send is retried once before the failure is
/// reported.
///
/// `Notifier` is `Send + Sync`, so it can be shared between threads (e.g. in an
/// [`Arc`](std::sync::Arc)). When several threads send the same pair at the
/// same time, only one of them talks to the transport; the others wait for its
/// outcome. Sends of *different* pairs run concurrently.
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
/// notifier.notify("ops@example.com", "disk full")?;
/// notifier.notify("ops@example.com", "disk full")?; // duplicate, skipped
/// assert_eq!(notifier.sent_count(), 1);
/// # Ok::<(), notifier::NotifyError>(())
/// ```
///
/// # Memory
///
/// Every successfully delivered pair is kept for the lifetime of the
/// `Notifier`, so memory grows with the number of distinct alerts sent.
pub struct Notifier<T> {
    transport: T,
    deliveries: Mutex<HashMap<Key, State>>,
    /// Signalled whenever an in-flight delivery finishes.
    finished: Condvar,
    sent: AtomicUsize,
}

impl<T: Transport> Notifier<T> {
    /// Creates a notifier that delivers through `transport`.
    #[must_use]
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            deliveries: Mutex::new(HashMap::new()),
            finished: Condvar::new(),
            sent: AtomicUsize::new(0),
        }
    }

    /// Sends `message` to `recipient`.
    ///
    /// If this notifier already delivered the same `(recipient, message)` pair,
    /// nothing is sent and `Ok(())` is returned. If another thread is
    /// delivering the same pair right now, this call waits for it: it returns
    /// `Ok(())` if that delivery succeeded, and makes its own attempt otherwise.
    ///
    /// # Errors
    ///
    /// Returns [`NotifyError`] if the transport fails, is retried once, and
    /// fails again. The pair is then not recorded as sent, so a later call
    /// will try again.
    pub fn notify(&self, recipient: &str, message: &str) -> Result<(), NotifyError> {
        let Some(claim) = self.claim(recipient, message) else {
            return Ok(());
        };

        let result = self
            .transport
            .send(recipient, message)
            .or_else(|_first| self.transport.send(recipient, message));

        match result {
            Ok(()) => {
                self.sent.fetch_add(1, Ordering::Relaxed);
                claim.complete();
                Ok(())
            }
            // Dropping the claim releases the pair so it can be tried again.
            Err(e) => Err(NotifyError::new(e)),
        }
    }

    /// Returns how many messages were actually delivered (duplicates excluded).
    #[must_use]
    pub fn sent_count(&self) -> usize {
        self.sent.load(Ordering::Relaxed)
    }

    /// Reserves the pair for delivery by the calling thread.
    ///
    /// Returns `None` if the pair was already delivered (possibly after waiting
    /// for a concurrent delivery to finish).
    fn claim(&self, recipient: &str, message: &str) -> Option<Claim<'_, T>> {
        let key = (recipient.to_owned(), message.to_owned());
        let mut deliveries = self.lock();
        loop {
            match deliveries.entry(key.clone()) {
                Entry::Vacant(slot) => {
                    slot.insert(State::InFlight);
                    return Some(Claim {
                        notifier: self,
                        key: Some(key),
                    });
                }
                Entry::Occupied(slot) => match *slot.get() {
                    State::Sent => return None,
                    State::InFlight => {
                        deliveries = self
                            .finished
                            .wait(deliveries)
                            .unwrap_or_else(PoisonError::into_inner);
                    }
                },
            }
        }
    }

    /// Locks the delivery table.
    ///
    /// Poisoning is ignored: the table is only mutated by single, non-panicking
    /// operations, so it is always consistent.
    fn lock(&self) -> MutexGuard<'_, HashMap<Key, State>> {
        self.deliveries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl<T> fmt::Debug for Notifier<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Recipients and message bodies are deliberately not printed.
        f.debug_struct("Notifier")
            .field("sent_count", &self.sent.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

/// Exclusive right to deliver one pair.
///
/// Completing it marks the pair as sent. Dropping it without completing (on
/// failure, or if the transport panics) releases the pair. Either way, waiting
/// threads are woken.
struct Claim<'a, T: Transport> {
    notifier: &'a Notifier<T>,
    key: Option<Key>,
}

impl<T: Transport> Claim<'_, T> {
    fn complete(mut self) {
        if let Some(key) = self.key.take() {
            self.notifier.lock().insert(key, State::Sent);
            self.notifier.finished.notify_all();
        }
    }
}

impl<T: Transport> Drop for Claim<'_, T> {
    fn drop(&mut self) {
        if let Some(key) = self.key.take() {
            self.notifier.lock().remove(&key);
            self.notifier.finished.notify_all();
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
    /// Only populated if backtraces are enabled (e.g. `RUST_BACKTRACE=1`).
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for NotifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("notification failed after retry")
    }
}

impl std::error::Error for NotifyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}
