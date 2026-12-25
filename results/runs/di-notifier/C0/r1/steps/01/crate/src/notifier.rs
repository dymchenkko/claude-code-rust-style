//! Deduplicating, retrying delivery on top of a [`Transport`].

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};

use crate::transport::{Transport, TransportError};

type Key = (String, String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Some thread is currently sending this pair.
    InFlight,
    /// This pair has been delivered successfully.
    Sent,
}

/// Sends alerts through a [`Transport`], skipping pairs that were already
/// delivered and retrying a failed send once.
///
/// `Notifier` is `Sync`; share it between threads (e.g. via `Arc`) and call
/// [`notify`](Self::notify) concurrently. Sends of different pairs run in
/// parallel; concurrent sends of the *same* pair are coalesced so the
/// transport delivers it at most once.
pub struct Notifier<T: Transport> {
    transport: T,
    state: Mutex<HashMap<Key, State>>,
    changed: Condvar,
    sent: AtomicUsize,
}

impl<T: Transport> Notifier<T> {
    /// Creates a notifier that owns `transport`.
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            state: Mutex::new(HashMap::new()),
            changed: Condvar::new(),
            sent: AtomicUsize::new(0),
        }
    }

    /// Sends `message` to `recipient`.
    ///
    /// Returns `Ok(())` immediately if this notifier already delivered the same
    /// `(recipient, message)` pair. If another thread is currently sending the
    /// same pair, waits for it: its success counts as ours; if it fails, this
    /// call makes its own attempt. A failed send is retried once; the error of
    /// the retry is returned if it also fails.
    pub fn notify(&self, recipient: &str, message: &str) -> Result<(), TransportError> {
        let key: Key = (recipient.to_owned(), message.to_owned());

        // Claim the pair, or find it already delivered.
        {
            let mut map = self.lock();
            loop {
                match map.get(&key) {
                    Some(State::Sent) => return Ok(()),
                    Some(State::InFlight) => {
                        map = self
                            .changed
                            .wait(map)
                            .unwrap_or_else(|e| e.into_inner());
                    }
                    None => {
                        map.insert(key.clone(), State::InFlight);
                        break;
                    }
                }
            }
        }

        // Send without holding the lock. The guard releases the claim even if
        // the transport panics, so waiters are never stuck.
        let mut claim = Claim { notifier: self, key: Some(key), delivered: false };
        let result = self
            .transport
            .send(recipient, message)
            .or_else(|_| self.transport.send(recipient, message));
        if result.is_ok() {
            self.sent.fetch_add(1, Ordering::Relaxed);
            claim.delivered = true;
        }
        drop(claim);
        result
    }

    /// Number of messages actually delivered by the transport.
    pub fn sent_count(&self) -> usize {
        self.sent.load(Ordering::Relaxed)
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Key, State>> {
        // The map is never left inconsistent by a panic, so poisoning is benign.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Resolves an in-flight claim: marks it sent on success, removes it otherwise.
struct Claim<'a, T: Transport> {
    notifier: &'a Notifier<T>,
    key: Option<Key>,
    delivered: bool,
}

impl<T: Transport> Drop for Claim<'_, T> {
    fn drop(&mut self) {
        let key = self.key.take().expect("claim resolved once");
        let mut map = self.notifier.lock();
        if self.delivered {
            map.insert(key, State::Sent);
        } else {
            map.remove(&key);
        }
        drop(map);
        self.notifier.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::Duration;

    /// Records sends; fails the first `fail_first` calls; optionally sleeps.
    #[derive(Default)]
    struct FakeTransport {
        calls: Mutex<Vec<Key>>,
        fail_first: AtomicUsize,
        delay: Option<Duration>,
    }

    impl FakeTransport {
        fn failing(n: usize) -> Self {
            Self { fail_first: AtomicUsize::new(n), ..Default::default() }
        }
        fn calls(&self) -> usize {
            self.calls.lock().unwrap().len()
        }
    }

    impl Transport for FakeTransport {
        fn send(&self, r: &str, m: &str) -> Result<(), TransportError> {
            self.calls.lock().unwrap().push((r.into(), m.into()));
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

    #[test]
    fn sends_and_counts() {
        let n = Notifier::new(FakeTransport::default());
        n.notify("ops", "disk full").unwrap();
        n.notify("ops", "cpu hot").unwrap();
        n.notify("dev", "disk full").unwrap();
        assert_eq!(n.sent_count(), 3);
        assert_eq!(n.transport.calls(), 3);
    }

    #[test]
    fn duplicate_is_skipped_and_succeeds() {
        let n = Notifier::new(FakeTransport::default());
        n.notify("ops", "disk full").unwrap();
        n.notify("ops", "disk full").unwrap();
        assert_eq!(n.sent_count(), 1);
        assert_eq!(n.transport.calls(), 1);
    }

    #[test]
    fn pair_is_not_confused_by_concatenation() {
        let n = Notifier::new(FakeTransport::default());
        n.notify("ab", "c").unwrap();
        n.notify("a", "bc").unwrap();
        assert_eq!(n.sent_count(), 2);
    }

    #[test]
    fn retries_once_after_failure() {
        let n = Notifier::new(FakeTransport::failing(1));
        n.notify("ops", "x").unwrap();
        assert_eq!(n.transport.calls(), 2);
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn reports_failure_when_retry_fails() {
        let n = Notifier::new(FakeTransport::failing(2));
        let err = n.notify("ops", "x").unwrap_err();
        assert_eq!(err.reason, "boom");
        assert_eq!(n.transport.calls(), 2);
        assert_eq!(n.sent_count(), 0);
    }

    #[test]
    fn failed_pair_is_not_marked_sent() {
        let n = Notifier::new(FakeTransport::failing(2));
        assert!(n.notify("ops", "x").is_err());
        n.notify("ops", "x").unwrap();
        assert_eq!(n.transport.calls(), 3);
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn concurrent_same_pair_delivers_once() {
        let t = FakeTransport { delay: Some(Duration::from_millis(20)), ..Default::default() };
        let n = Arc::new(Notifier::new(t));
        let threads = 16;
        let barrier = Arc::new(Barrier::new(threads));
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                let (n, b) = (n.clone(), barrier.clone());
                thread::spawn(move || {
                    b.wait();
                    n.notify("ops", "disk full")
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap().unwrap();
        }
        assert_eq!(n.transport.calls(), 1);
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn concurrent_distinct_pairs_all_delivered() {
        let n = Arc::new(Notifier::new(FakeTransport::default()));
        let handles: Vec<_> = (0..8)
            .map(|t| {
                let n = n.clone();
                thread::spawn(move || {
                    for i in 0..50 {
                        // Every thread sends the same 50 messages plus 50 of its own.
                        n.notify("ops", &format!("shared {i}")).unwrap();
                        n.notify("ops", &format!("t{t} {i}")).unwrap();
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(n.sent_count(), 50 + 8 * 50);
        assert_eq!(n.transport.calls(), 50 + 8 * 50);
    }

    #[test]
    fn waiter_tries_itself_if_in_flight_send_fails() {
        // First thread's send + retry both fail; the waiting thread then sends.
        let t = FakeTransport {
            fail_first: AtomicUsize::new(2),
            delay: Some(Duration::from_millis(30)),
            ..Default::default()
        };
        let n = Arc::new(Notifier::new(t));
        let first = {
            let n = n.clone();
            thread::spawn(move || n.notify("ops", "x"))
        };
        thread::sleep(Duration::from_millis(10));
        let second = n.notify("ops", "x");
        assert!(first.join().unwrap().is_err());
        assert!(second.is_ok());
        assert_eq!(n.transport.calls(), 3);
        assert_eq!(n.sent_count(), 1);
    }

    #[test]
    fn panicking_transport_does_not_block_others() {
        struct PanicOnce(AtomicUsize);
        impl Transport for PanicOnce {
            fn send(&self, _: &str, _: &str) -> Result<(), TransportError> {
                if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
                    panic!("transport bug");
                }
                Ok(())
            }
        }
        let n = Arc::new(Notifier::new(PanicOnce(AtomicUsize::new(0))));
        let n2 = n.clone();
        assert!(thread::spawn(move || n2.notify("ops", "x")).join().is_err());
        n.notify("ops", "x").unwrap();
        assert_eq!(n.sent_count(), 1);
    }
}
