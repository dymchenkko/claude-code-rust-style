//! Deduplicating, retrying notifier.

use std::collections::HashMap;
use std::sync::{Condvar, Mutex, MutexGuard};

use crate::transport::{Transport, TransportError};

/// Delivery state of a (recipient, message) pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Some thread is currently sending this pair.
    InFlight,
    /// This pair has been delivered successfully.
    Sent,
}

type Key = (String, String);

#[derive(Default)]
struct Inner {
    /// Pairs that are delivered or being delivered. Failed pairs are removed
    /// so they can be attempted again by a later call.
    pairs: HashMap<Key, State>,
    /// Number of messages actually delivered by the transport.
    sent: usize,
}

/// Sends alerts through a [`Transport`], skipping duplicates and retrying
/// once on failure.
///
/// `Notifier` is `Send + Sync` and may be shared between threads (e.g. in an
/// `Arc`). The transport is never called while the internal lock is held, so
/// distinct messages are sent concurrently. Concurrent calls for the *same*
/// (recipient, message) pair are coalesced: one thread sends, the others wait
/// for its outcome, so a pair is never delivered twice.
pub struct Notifier<T: Transport> {
    transport: T,
    inner: Mutex<Inner>,
    done: Condvar,
}

impl<T: Transport> Notifier<T> {
    /// Creates a notifier that owns `transport`.
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            inner: Mutex::new(Inner::default()),
            done: Condvar::new(),
        }
    }

    /// Sends `message` to `recipient`.
    ///
    /// If this notifier already delivered the same pair, nothing is sent and
    /// `Ok(())` is returned. If the transport fails, the send is retried once;
    /// if the retry also fails its error is returned, and a later call may try
    /// the pair again.
    pub fn notify(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        let key: Key = (recipient.to_owned(), message.to_owned());

        {
            let mut inner = self.lock();
            loop {
                match inner.pairs.get(&key) {
                    Some(State::Sent) => return Ok(()),
                    Some(State::InFlight) => {
                        inner = self.done.wait(inner).unwrap_or_else(|e| e.into_inner());
                    }
                    None => {
                        inner.pairs.insert(key.clone(), State::InFlight);
                        break;
                    }
                }
            }
        }

        // Clears the in-flight marker even if the transport panics, so
        // waiting threads are not blocked forever.
        let guard = InFlightGuard { notifier: self, key: Some(key) };

        let result = self
            .transport
            .send(recipient, message)
            .or_else(|_| self.transport.send(recipient, message));

        guard.finish(result.is_ok());
        result
    }

    /// Number of messages actually delivered by the transport.
    pub fn sent_count(&self) -> usize {
        self.lock().sent
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // No invariant can be broken mid-update, so a poisoned lock is safe to reuse.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

struct InFlightGuard<'a, T: Transport> {
    notifier: &'a Notifier<T>,
    key: Option<Key>,
}

impl<T: Transport> InFlightGuard<'_, T> {
    fn finish(mut self, delivered: bool) {
        let key = self.key.take().expect("finish called once");
        let mut inner = self.notifier.lock();
        if delivered {
            inner.pairs.insert(key, State::Sent);
            inner.sent += 1;
        } else {
            inner.pairs.remove(&key);
        }
        drop(inner);
        self.notifier.done.notify_all();
    }
}

impl<T: Transport> Drop for InFlightGuard<'_, T> {
    fn drop(&mut self) {
        if let Some(key) = self.key.take() {
            self.notifier.lock().pairs.remove(&key);
            self.notifier.done.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::Duration;

    /// Records every send attempt; fails the first `fail_first` attempts.
    #[derive(Default)]
    struct FakeTransport {
        attempts: Mutex<Vec<(String, String)>>,
        fail_first: AtomicUsize,
        delay: Option<Duration>,
    }

    impl FakeTransport {
        fn failing(n: usize) -> Self {
            Self { fail_first: AtomicUsize::new(n), ..Default::default() }
        }
        fn attempts(&self) -> usize {
            self.attempts.lock().unwrap().len()
        }
    }

    impl Transport for FakeTransport {
        fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
            self.attempts.lock().unwrap().push((recipient.into(), message.into()));
            if let Some(d) = self.delay {
                thread::sleep(d);
            }
            let failed = self
                .fail_first
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_ok();
            if failed {
                Err(TransportError { reason: "boom".into() })
            } else {
                Ok(())
            }
        }
    }

    // Lets tests inspect the transport after handing ownership to the notifier.
    impl Transport for Arc<FakeTransport> {
        fn send(&self, r: &str, m: &str) -> Result<(), TransportError> {
            (**self).send(r, m)
        }
    }

    #[test]
    fn sends_and_counts() {
        let t = Arc::new(FakeTransport::default());
        let n = Notifier::new(t.clone());
        assert_eq!(n.sent_count(), 0);
        n.notify("alice", "disk full").unwrap();
        n.notify("bob", "disk full").unwrap();
        n.notify("alice", "cpu hot").unwrap();
        assert_eq!(n.sent_count(), 3);
        assert_eq!(t.attempts(), 3);
        assert_eq!(t.attempts.lock().unwrap()[0], ("alice".into(), "disk full".into()));
    }

    #[test]
    fn duplicate_is_skipped_and_succeeds() {
        let t = Arc::new(FakeTransport::default());
        let n = Notifier::new(t.clone());
        n.notify("alice", "disk full").unwrap();
        n.notify("alice", "disk full").unwrap();
        assert_eq!(n.sent_count(), 1);
        assert_eq!(t.attempts(), 1);
    }

    #[test]
    fn retries_once_after_failure() {
        let t = Arc::new(FakeTransport::failing(1));
        let n = Notifier::new(t.clone());
        n.notify("alice", "disk full").unwrap();
        assert_eq!(t.attempts(), 2);
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn reports_failure_when_retry_fails() {
        let t = Arc::new(FakeTransport::failing(2));
        let n = Notifier::new(t.clone());
        let err = n.notify("alice", "disk full").unwrap_err();
        assert_eq!(err.reason, "boom");
        assert_eq!(t.attempts(), 2);
        assert_eq!(n.sent_count(), 0);
    }

    #[test]
    fn failed_pair_is_not_deduplicated() {
        let t = Arc::new(FakeTransport::failing(2));
        let n = Notifier::new(t.clone());
        assert!(n.notify("alice", "disk full").is_err());
        n.notify("alice", "disk full").unwrap();
        assert_eq!(t.attempts(), 3);
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn works_with_owned_transport() {
        let n = Notifier::new(FakeTransport::default());
        n.notify("alice", "x").unwrap();
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn concurrent_same_pair_sent_once() {
        let t = Arc::new(FakeTransport {
            delay: Some(Duration::from_millis(20)),
            ..Default::default()
        });
        let n = Arc::new(Notifier::new(t.clone()));
        let threads = 16;
        let barrier = Arc::new(Barrier::new(threads));
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                let (n, b) = (n.clone(), barrier.clone());
                thread::spawn(move || {
                    b.wait();
                    n.notify("alice", "disk full")
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap().unwrap();
        }
        assert_eq!(t.attempts(), 1);
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn concurrent_waiter_takes_over_after_failure() {
        // First sender fails both attempts; a waiter must then try itself.
        let t = Arc::new(FakeTransport {
            fail_first: AtomicUsize::new(2),
            delay: Some(Duration::from_millis(20)),
            ..Default::default()
        });
        let n = Arc::new(Notifier::new(t.clone()));
        let barrier = Arc::new(Barrier::new(2));
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let (n, b) = (n.clone(), barrier.clone());
                thread::spawn(move || {
                    b.wait();
                    n.notify("alice", "disk full")
                })
            })
            .collect();
        let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert_eq!(t.attempts(), 3);
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn concurrent_distinct_pairs_all_delivered() {
        let t = Arc::new(FakeTransport::default());
        let n = Arc::new(Notifier::new(t.clone()));
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let n = n.clone();
                thread::spawn(move || {
                    for j in 0..50 {
                        // Every pair is sent by two threads.
                        n.notify(&format!("user{}", i % 4), &format!("msg{j}")).unwrap();
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(n.sent_count(), 4 * 50);
        assert_eq!(t.attempts(), 4 * 50);
    }

    #[test]
    fn panicking_transport_does_not_block_waiters() {
        struct Panicky(AtomicUsize);
        impl Transport for Panicky {
            fn send(&self, _: &str, _: &str) -> Result<(), TransportError> {
                if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
                    panic!("transport bug");
                }
                Ok(())
            }
        }
        let n = Arc::new(Notifier::new(Panicky(AtomicUsize::new(0))));
        let n2 = n.clone();
        assert!(thread::spawn(move || n2.notify("a", "m")).join().is_err());
        n.notify("a", "m").unwrap();
        assert_eq!(n.sent_count(), 1);
    }
}
