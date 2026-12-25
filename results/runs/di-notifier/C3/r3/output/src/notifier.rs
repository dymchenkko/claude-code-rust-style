//! Deduplicating, retrying delivery on top of a [`Transport`].
//!
//! [`Notifier`] wraps a single transport and adds two behaviors:
//!
//! - **Deduplication.** Each `(recipient, message)` pair is delivered at most
//!   once per notifier. Repeating a pair that was already delivered is a no-op
//!   that reports success.
//! - **One retry.** If the transport fails, the send is attempted once more
//!   before the error is returned to the caller.
//!
//! A `Notifier` is `Sync` and is meant to be shared between threads (e.g. via
//! `Arc` or scoped threads). Concurrent calls for the *same* pair never cause a
//! duplicate delivery: while one call is sending a pair, other calls for that
//! pair wait for its outcome. If it succeeds they return `Ok(())` without
//! sending; if it fails, one of them makes its own attempt. Calls for different
//! pairs proceed in parallel.
//!
//! Delivered pairs are remembered for the lifetime of the notifier, so memory
//! grows with the number of distinct pairs delivered.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Condvar, Mutex, MutexGuard};

use crate::transport::{Transport, TransportError};

/// A `(recipient, message)` pair.
type Key = (String, String);

/// Delivery state of a pair. Pairs absent from the map have never been
/// delivered and are not currently being sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    InFlight,
    Sent,
}

#[derive(Debug, Default)]
struct State {
    pairs: HashMap<Key, Status>,
    sent: usize,
}

/// Sends alerts through a [`Transport`], skipping duplicates and retrying once.
///
/// See the [module docs](self) for the deduplication and concurrency rules.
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
/// notifier.notify("oncall", "disk full")?; // duplicate, skipped
/// assert_eq!(notifier.sent_count(), 1);
/// # Ok::<(), TransportError>(())
/// ```
pub struct Notifier<T> {
    transport: T,
    state: Mutex<State>,
    changed: Condvar,
}

impl<T: Transport> Notifier<T> {
    /// Creates a notifier that delivers through `transport`.
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
        }
    }

    /// Sends `message` to `recipient`, unless this pair was already delivered.
    ///
    /// Returns `Ok(())` if the message was delivered by this call or had been
    /// delivered before. On a transport failure the send is retried once.
    ///
    /// # Errors
    ///
    /// Returns the transport's error from the retry if both attempts fail. The
    /// pair is then not considered delivered, so a later call will try again.
    ///
    /// # Panics
    ///
    /// Propagates any panic raised by the transport. The pair is then treated
    /// as undelivered, and other callers waiting on it are released.
    pub fn notify(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        let key: Key = (recipient.to_owned(), message.to_owned());

        let mut state = self.lock();
        loop {
            match state.pairs.get(&key) {
                Some(Status::Sent) => return Ok(()),
                Some(Status::InFlight) => {
                    state = self
                        .changed
                        .wait(state)
                        .expect("notifier state lock poisoned");
                }
                None => break,
            }
        }
        state.pairs.insert(key.clone(), Status::InFlight);
        drop(state);

        // Ensures the in-flight marker is cleared and waiters are woken even if
        // the transport panics.
        let mut claim = Claim {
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

    /// Returns the number of messages actually delivered by this notifier.
    ///
    /// Skipped duplicates and failed sends are not counted.
    pub fn sent_count(&self) -> usize {
        self.lock().sent
    }

    /// Returns a reference to the underlying transport.
    pub fn transport(&self) -> &T {
        &self.transport
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // The lock is never held while calling into the transport, so
        // poisoning can only result from a bug in this module.
        self.state.lock().expect("notifier state lock poisoned")
    }
}

impl<T> fmt::Debug for Notifier<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sent = self.state.lock().map_or(0, |s| s.sent);
        f.debug_struct("Notifier")
            .field("sent", &sent)
            .finish_non_exhaustive()
    }
}

/// Exclusive right to send one pair; resolves its in-flight marker on drop.
struct Claim<'a, T: Transport> {
    notifier: &'a Notifier<T>,
    key: Option<Key>,
}

impl<T: Transport> Claim<'_, T> {
    fn finish(&mut self, delivered: bool) {
        let Some(key) = self.key.take() else { return };
        let mut state = self.notifier.lock();
        if delivered {
            state.pairs.insert(key, Status::Sent);
            state.sent += 1;
        } else {
            state.pairs.remove(&key);
        }
        drop(state);
        self.notifier.changed.notify_all();
    }
}

impl<T: Transport> Drop for Claim<'_, T> {
    fn drop(&mut self) {
        self.finish(false);
    }
}
