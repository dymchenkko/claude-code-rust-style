//! Deduplicating, retrying delivery on top of a [`Transport`].

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt;
use std::sync::{Condvar, Mutex, MutexGuard};

use crate::transport::{Transport, TransportError};

/// Delivery state of a single `(recipient, message)` pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Delivery {
    /// A thread is currently sending this pair.
    InFlight,
    /// The pair was delivered successfully.
    Sent,
}

/// State shared between all callers of [`Notifier::notify`].
#[derive(Debug, Default)]
struct State {
    pairs: HashMap<(String, String), Delivery>,
    sent: usize,
}

/// Sends alerts through a [`Transport`], skipping duplicates and retrying failures once.
///
/// Each `(recipient, message)` pair is delivered at most once per notifier. If
/// several threads notify the same pair at the same time, only one of them
/// talks to the transport; the others wait for its outcome. Different pairs
/// are sent concurrently.
///
/// Delivered pairs are remembered for the lifetime of the notifier, so memory
/// grows with the number of distinct pairs sent.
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
///         println!("{recipient}: {message}");
///         Ok(())
///     }
/// }
///
/// let notifier = Notifier::new(Stdout);
/// notifier.notify("ops@example.com", "disk full")?;
/// notifier.notify("ops@example.com", "disk full")?; // duplicate, skipped
/// assert_eq!(notifier.sent_count(), 1);
/// # Ok::<(), TransportError>(())
/// ```
pub struct Notifier<T> {
    transport: T,
    state: Mutex<State>,
    /// Signalled whenever an in-flight delivery finishes.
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

    /// Sends `message` to `recipient`, unless this pair was already delivered.
    ///
    /// A pair already delivered by this notifier is skipped and reported as
    /// success. Otherwise the transport is called; if it fails, the send is
    /// retried once. If another thread is currently delivering the same pair,
    /// this call blocks until that delivery finishes and then either returns
    /// success (it was delivered) or makes its own attempt (it failed).
    ///
    /// # Errors
    ///
    /// Returns the [`TransportError`] of the retry if both the initial attempt
    /// and the retry fail.
    ///
    /// # Panics
    ///
    /// Panics if the internal lock is poisoned, i.e. another thread panicked
    /// while holding it.
    pub fn notify(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        let key = (recipient.to_owned(), message.to_owned());
        {
            let mut state = self.lock();
            loop {
                match state.pairs.entry(key.clone()) {
                    Entry::Occupied(e) if *e.get() == Delivery::Sent => return Ok(()),
                    Entry::Occupied(_) => {
                        state = self.done.wait(state).expect("notifier state lock poisoned");
                    }
                    Entry::Vacant(e) => {
                        e.insert(Delivery::InFlight);
                        break;
                    }
                }
            }
        }

        // Releases the in-flight claim even if the transport panics, so that
        // waiting threads are never blocked forever.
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

    /// Returns the number of messages actually delivered by the transport.
    ///
    /// Skipped duplicates are not counted.
    ///
    /// # Panics
    ///
    /// Panics if the internal lock is poisoned.
    pub fn sent_count(&self) -> usize {
        self.lock().sent
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("notifier state lock poisoned")
    }
}

impl<T> fmt::Debug for Notifier<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Notifier").finish_non_exhaustive()
    }
}

/// An exclusive claim on delivering one pair; resolved on `finish` or drop.
struct Claim<'a, T: Transport> {
    notifier: &'a Notifier<T>,
    key: Option<(String, String)>,
}

impl<T: Transport> Claim<'_, T> {
    fn finish(mut self, delivered: bool) {
        self.resolve(delivered);
    }

    fn resolve(&mut self, delivered: bool) {
        let Some(key) = self.key.take() else { return };
        // Avoid a double panic if we are unwinding with a poisoned lock.
        let mut state = match self.notifier.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if delivered {
            state.pairs.insert(key, Delivery::Sent);
            state.sent += 1;
        } else {
            state.pairs.remove(&key);
        }
        drop(state);
        self.notifier.done.notify_all();
    }
}

impl<T: Transport> Drop for Claim<'_, T> {
    fn drop(&mut self) {
        self.resolve(false);
    }
}
