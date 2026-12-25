//! Deduplicating, retrying delivery on top of a [`Transport`].

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};

use crate::transport::{Transport, TransportError};

/// A `(recipient, message)` pair.
type Key = (String, String);

/// Delivery state of a `(recipient, message)` pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Some thread is currently delivering this pair.
    InFlight,
    /// This pair was delivered successfully.
    Sent,
}

/// Sends alerts through a [`Transport`], skipping duplicates and retrying once on failure.
///
/// A `Notifier` remembers every `(recipient, message)` pair it has delivered
/// successfully. Notifying the same pair again is a no-op that reports success.
/// Failed deliveries are not remembered, so they can be attempted again later.
///
/// `Notifier` is `Send + Sync`; share it between threads with a reference or an
/// `Arc`. Concurrent calls for the same pair never deliver it twice: while one
/// thread is delivering a pair, other threads notifying the same pair wait for
/// the outcome. If that delivery fails, one of the waiting threads makes its own
/// attempt. Calls for different pairs proceed in parallel; the transport is
/// never invoked while an internal lock is held.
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
/// notifier.notify("oncall", "disk full")?;
/// notifier.notify("oncall", "disk full")?; // Duplicate, skipped.
/// assert_eq!(notifier.sent_count(), 1);
/// # Ok::<(), TransportError>(())
/// ```
pub struct Notifier<T> {
    transport: T,
    states: Mutex<HashMap<Key, State>>,
    /// Signalled whenever an in-flight delivery finishes, successfully or not.
    finished: Condvar,
    sent: AtomicUsize,
}

impl<T: Transport> Notifier<T> {
    /// Creates a notifier that delivers through `transport`.
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            states: Mutex::new(HashMap::new()),
            finished: Condvar::new(),
            sent: AtomicUsize::new(0),
        }
    }

    /// Sends `message` to `recipient`, unless this notifier already delivered that pair.
    ///
    /// A failed delivery is retried once. If another thread is currently
    /// delivering the same pair, this call blocks until that delivery finishes.
    ///
    /// # Errors
    ///
    /// Returns the transport's error if both the initial attempt and the retry
    /// fail. The pair is then not recorded as sent.
    ///
    /// # Panics
    ///
    /// Propagates a panic from the transport. Panics if an internal lock was
    /// poisoned, which indicates a bug in this crate.
    pub fn notify(
        &self,
        recipient: impl AsRef<str>,
        message: impl AsRef<str>,
    ) -> Result<(), TransportError> {
        let (recipient, message) = (recipient.as_ref(), message.as_ref());
        let key = (recipient.to_owned(), message.to_owned());

        let mut states = self.lock();
        loop {
            match states.get(&key) {
                Some(State::Sent) => return Ok(()),
                Some(State::InFlight) => {
                    states = self
                        .finished
                        .wait(states)
                        .expect("notifier state lock poisoned");
                }
                None => break,
            }
        }
        states.insert(key.clone(), State::InFlight);
        drop(states);

        // Ensures the in-flight marker is cleared and waiters are woken even if
        // the transport panics.
        let claim = Claim {
            notifier: self,
            key: Some(key),
        };
        let result = self
            .transport
            .send(recipient, message)
            .or_else(|_| self.transport.send(recipient, message));
        claim.finish(result.is_ok());
        result
    }

    /// Returns how many messages were actually delivered by the transport.
    ///
    /// Skipped duplicates and failed deliveries are not counted.
    pub fn sent_count(&self) -> usize {
        self.sent.load(Ordering::Acquire)
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Key, State>> {
        self.states.lock().expect("notifier state lock poisoned")
    }
}

impl<T> fmt::Debug for Notifier<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Notifier")
            .field("sent_count", &self.sent.load(Ordering::Acquire))
            .finish_non_exhaustive()
    }
}

/// Exclusive right to deliver one pair; resolves the in-flight marker on drop.
struct Claim<'a, T: Transport> {
    notifier: &'a Notifier<T>,
    key: Option<Key>,
}

impl<T: Transport> Claim<'_, T> {
    fn finish(mut self, delivered: bool) {
        self.resolve(delivered);
    }

    fn resolve(&mut self, delivered: bool) {
        let Some(key) = self.key.take() else { return };
        let mut states = self.notifier.lock();
        match states.entry(key) {
            Entry::Occupied(mut entry) => {
                debug_assert_eq!(
                    *entry.get(),
                    State::InFlight,
                    "claimed pair must be in flight"
                );
                if delivered {
                    entry.insert(State::Sent);
                    // Incremented under the lock so it is visible no later than the `Sent` marker.
                    self.notifier.sent.fetch_add(1, Ordering::AcqRel);
                } else {
                    entry.remove();
                }
            }
            Entry::Vacant(_) => unreachable!("claimed pair vanished from notifier state"),
        }
        drop(states);
        self.notifier.finished.notify_all();
    }
}

impl<T: Transport> Drop for Claim<'_, T> {
    fn drop(&mut self) {
        // Only reached with a pending key if the transport panicked.
        self.resolve(false);
    }
}
