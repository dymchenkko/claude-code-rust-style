//! Deduplicating, retrying delivery on top of a [`Transport`].

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};

use crate::transport::{Transport, TransportError};

/// How many times a failed send is retried before the error is reported.
///
/// The requirement is "retry once": one initial attempt plus one retry.
/// Raising this multiplies the worst-case latency of [`Notifier::notify`]
/// and the load placed on a failing backend.
const RETRIES: usize = 1;

/// A (recipient, message) pair.
type Key = (String, String);

/// Delivery state of a (recipient, message) pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Some thread is currently sending this pair.
    InFlight,
    /// This pair was delivered successfully.
    Delivered,
}

/// Sends alerts through a [`Transport`], skipping duplicates and retrying failures.
///
/// Each distinct (recipient, message) pair is delivered at most once per
/// `Notifier`. Once a pair has been delivered, later calls to
/// [`notify`](Self::notify) with the same pair return `Ok(())` without
/// touching the transport.
///
/// `Notifier` is `Send + Sync` and is meant to be shared between threads
/// (e.g., behind an `Arc` or via scoped threads). Different pairs are sent
/// concurrently; concurrent calls for the *same* pair are coalesced: one
/// caller sends while the others wait for its outcome. If that send
/// succeeds, the waiters return `Ok(())`; if it fails, one waiter takes over
/// and makes its own attempt.
///
/// # Examples
///
/// ```
/// use notifier::Notifier;
/// use notifier::transport::{Transport, TransportError};
///
/// struct Console;
///
/// impl Transport for Console {
///     fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
///         println!("to {recipient}: {message}");
///         Ok(())
///     }
/// }
///
/// let notifier = Notifier::new(Console);
/// notifier.notify("oncall", "disk full")?;
/// notifier.notify("oncall", "disk full")?; // duplicate, skipped
/// assert_eq!(notifier.sent_count(), 1);
/// # Ok::<(), TransportError>(())
/// ```
pub struct Notifier<T> {
    transport: T,
    states: Mutex<HashMap<Key, State>>,
    /// Signalled whenever an in-flight pair leaves the `InFlight` state.
    settled: Condvar,
    sent: AtomicUsize,
}

impl<T: Transport> Notifier<T> {
    /// Creates a notifier that delivers through `transport`.
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            states: Mutex::new(HashMap::new()),
            settled: Condvar::new(),
            sent: AtomicUsize::new(0),
        }
    }

    /// Sends `message` to `recipient`, unless this pair was already delivered.
    ///
    /// A failed send is retried once. If another thread is currently sending
    /// the same pair, this call waits for that attempt to finish first.
    ///
    /// # Errors
    ///
    /// Returns the transport's error from the final attempt if the initial
    /// send and its retry both fail. The pair is then not recorded as
    /// delivered, so a later call will try again.
    pub fn notify(&self, recipient: impl AsRef<str>, message: impl AsRef<str>) -> Result<(), TransportError> {
        let (recipient, message) = (recipient.as_ref(), message.as_ref());
        let key = (recipient.to_owned(), message.to_owned());

        let Some(claim) = self.claim(key) else {
            return Ok(());
        };

        let mut result = self.transport.send(recipient, message);
        for _ in 0..RETRIES {
            if result.is_ok() {
                break;
            }
            result = self.transport.send(recipient, message);
        }

        if result.is_ok() {
            self.sent.fetch_add(1, Ordering::Relaxed);
            claim.finish(State::Delivered);
        }
        // On failure `claim` is dropped, which releases the pair.
        result
    }

    /// Returns the number of messages actually delivered by the transport.
    ///
    /// Skipped duplicates are not counted; each pair counts at most once.
    pub fn sent_count(&self) -> usize {
        self.sent.load(Ordering::Relaxed)
    }

    /// Marks `key` as in flight for the caller, or returns `None` if it was delivered.
    ///
    /// Blocks while another thread holds the pair in flight.
    fn claim(&self, key: Key) -> Option<Claim<'_, T>> {
        let mut states = self.lock();
        loop {
            match states.get(&key) {
                Some(State::Delivered) => return None,
                Some(State::InFlight) => {
                    states = self
                        .settled
                        .wait(states)
                        .expect("notifier state lock poisoned by a panicking thread");
                }
                None => {
                    states.insert(key.clone(), State::InFlight);
                    return Some(Claim { notifier: self, key, done: false });
                }
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Key, State>> {
        self.states
            .lock()
            .expect("notifier state lock poisoned by a panicking thread")
    }
}

impl<T> fmt::Debug for Notifier<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Notifier")
            .field("sent", &self.sent.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

/// Exclusive right to send one pair; releases it on drop.
///
/// Dropping without [`finish`](Self::finish) (send failure, or a panicking
/// transport) removes the in-flight marker so waiters are not stuck forever.
struct Claim<'a, T: Transport> {
    notifier: &'a Notifier<T>,
    key: Key,
    done: bool,
}

impl<T: Transport> Claim<'_, T> {
    fn finish(mut self, state: State) {
        self.notifier.lock().insert(std::mem::take(&mut self.key), state);
        self.done = true;
        self.notifier.settled.notify_all();
    }
}

impl<T: Transport> Drop for Claim<'_, T> {
    fn drop(&mut self) {
        if !self.done {
            // Avoid a double panic if the lock is poisoned while unwinding.
            if let Ok(mut states) = self.notifier.states.lock() {
                states.remove(&self.key);
            }
            self.notifier.settled.notify_all();
        }
    }
}
