//! Atomic groups of changes applied with [`Store::apply`].

use std::collections::HashMap;
use std::fmt;

use super::Store;
use crate::clock::Clock;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Put(String, Vec<u8>),
    Remove(String),
}

/// A list of changes that [`Store::apply`] makes all together or not at all.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    ops: Vec<Op>,
}

impl Batch {
    /// Creates an empty batch.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a change that stores `value` under `key` with no expiry, like
    /// [`Store::set`]: any existing value and expiry are replaced.
    pub fn put(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) -> &mut Self {
        self.ops.push(Op::Put(key.into(), value.into()));
        self
    }

    /// Adds a change that removes `key`. When the batch is applied, `key` must
    /// have a live value at that point in the batch (either already in the
    /// store or put by an earlier change in this batch), or the whole batch fails.
    pub fn remove(&mut self, key: impl Into<String>) -> &mut Self {
        self.ops.push(Op::Remove(key.into()));
        self
    }

    /// Number of changes in the batch.
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// Returns `true` if the batch has no changes.
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }
}

/// Why [`Store::apply`] rejected a batch. The store is unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum BatchError {
    /// A `remove` targeted a key with no live value at that point in the batch.
    KeyNotFound {
        /// The key that had no live value.
        key: String,
        /// Position of the failing change in the batch, counting from 0.
        index: usize,
    },
}

impl fmt::Display for BatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BatchError::KeyNotFound { key, index } => {
                write!(
                    f,
                    "batch change {index} removes key {key:?}, which has no live value"
                )
            }
        }
    }
}

impl std::error::Error for BatchError {}

impl<C: Clock> Store<C> {
    /// Applies every change in `batch` in order, or none of them.
    ///
    /// The whole batch is evaluated at a single instant: a key counts as live
    /// if it is live when `apply` is called, so a TTL running out partway
    /// through can't make the batch half-succeed.
    ///
    /// # Errors
    ///
    /// Returns [`BatchError::KeyNotFound`] if a `remove` targets a key with no
    /// live value at that point in the batch: missing, expired, or removed by
    /// an earlier change in the same batch. In that case the store is unchanged.
    pub fn apply(&mut self, batch: Batch) -> Result<(), BatchError> {
        let now = self.clock.now_millis();

        // Dry run: work out whether each removal will find a live key,
        // tracking the batch's own effects without touching the store.
        let mut overlay: HashMap<&str, bool> = HashMap::new();
        for (index, op) in batch.ops.iter().enumerate() {
            match op {
                Op::Put(key, _) => {
                    overlay.insert(key, true);
                }
                Op::Remove(key) => {
                    let live = match overlay.get(key.as_str()) {
                        Some(&live) => live,
                        None => self.entries.get(key).is_some_and(|e| e.is_live(now)),
                    };
                    if !live {
                        return Err(BatchError::KeyNotFound {
                            key: key.clone(),
                            index,
                        });
                    }
                    overlay.insert(key, false);
                }
            }
        }
        drop(overlay);

        // Every change is now known to succeed, and none of the steps below can fail.
        for op in batch.ops {
            match op {
                Op::Put(key, value) => self.insert(key, value, None),
                Op::Remove(key) => {
                    self.entries.remove(&key);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;
    use std::time::Duration;

    fn store() -> (Store<ManualClock>, ManualClock) {
        let clock = ManualClock::new();
        (Store::new(clock.clone()), clock)
    }

    /// Every stored entry, including expired ones, for checking the store is untouched.
    fn snapshot(s: &Store<ManualClock>) -> Vec<(String, Vec<u8>, Option<u64>)> {
        let mut v: Vec<_> = s
            .entries
            .iter()
            .map(|(k, e)| (k.clone(), e.value.clone(), e.expires_at))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn empty_batch_is_a_no_op() {
        let (mut s, _) = store();
        s.set("a", b"1".to_vec());
        let batch = Batch::new();
        assert!(batch.is_empty());
        s.apply(batch).unwrap();
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn puts_and_removes_are_applied() {
        let (mut s, _) = store();
        s.set("old", b"x".to_vec());
        let mut b = Batch::new();
        b.put("a", b"1".to_vec())
            .put("b", b"2".to_vec())
            .remove("old");
        assert_eq!(b.len(), 3);
        s.apply(b).unwrap();
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.get("b"), Some(b"2".to_vec()));
        assert_eq!(s.get("old"), None);
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn changes_apply_in_order() {
        let (mut s, _) = store();
        let mut b = Batch::new();
        b.put("k", b"1".to_vec()).put("k", b"2".to_vec());
        b.put("gone", b"x".to_vec()).remove("gone");
        b.put("back", b"x".to_vec())
            .remove("back")
            .put("back", b"y".to_vec());
        s.apply(b).unwrap();
        assert_eq!(s.get("k"), Some(b"2".to_vec()));
        assert_eq!(s.get("gone"), None);
        assert_eq!(s.get("back"), Some(b"y".to_vec()));
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn remove_of_key_put_earlier_in_batch_succeeds() {
        let (mut s, _) = store();
        let mut b = Batch::new();
        b.put("new", b"1".to_vec()).remove("new");
        s.apply(b).unwrap();
        assert!(s.is_empty());
    }

    #[test]
    fn put_replaces_ttl() {
        let (mut s, clock) = store();
        s.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        let mut b = Batch::new();
        b.put("k", b"new".to_vec());
        s.apply(b).unwrap();
        clock.advance_millis(1_000);
        assert_eq!(s.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn missing_key_fails_and_names_it() {
        let (mut s, _) = store();
        s.set("a", b"1".to_vec());
        let before = snapshot(&s);
        let mut b = Batch::new();
        b.put("a", b"changed".to_vec())
            .put("new", b"n".to_vec())
            .remove("nope")
            .put("z", b"z".to_vec());
        let err = s.apply(b).unwrap_err();
        assert_eq!(
            err,
            BatchError::KeyNotFound {
                key: "nope".into(),
                index: 2
            }
        );
        assert_eq!(snapshot(&s), before);
        assert!(err.to_string().contains("\"nope\""));
    }

    #[test]
    fn expired_key_fails_and_leaves_store_unchanged() {
        let (mut s, clock) = store();
        s.set("keep", b"k".to_vec());
        s.set_with_ttl("old", b"o".to_vec(), Duration::from_millis(5));
        clock.advance_millis(5);
        let before = snapshot(&s);
        let mut b = Batch::new();
        b.remove("keep").remove("old");
        let err = s.apply(b).unwrap_err();
        assert_eq!(
            err,
            BatchError::KeyNotFound {
                key: "old".into(),
                index: 1
            }
        );
        assert_eq!(snapshot(&s), before);
        assert_eq!(s.get("keep"), Some(b"k".to_vec()));
    }

    #[test]
    fn removing_twice_in_one_batch_fails() {
        let (mut s, _) = store();
        s.set("a", b"1".to_vec());
        let before = snapshot(&s);
        let mut b = Batch::new();
        b.remove("a").remove("a");
        let err = s.apply(b).unwrap_err();
        assert_eq!(
            err,
            BatchError::KeyNotFound {
                key: "a".into(),
                index: 1
            }
        );
        assert_eq!(snapshot(&s), before);
    }

    #[test]
    fn remove_before_put_of_same_key_fails() {
        let (mut s, _) = store();
        let mut b = Batch::new();
        b.remove("k").put("k", b"v".to_vec());
        let err = s.apply(b).unwrap_err();
        assert_eq!(
            err,
            BatchError::KeyNotFound {
                key: "k".into(),
                index: 0
            }
        );
        assert!(s.is_empty());
    }

    #[test]
    fn first_failing_key_is_reported() {
        let (mut s, _) = store();
        let mut b = Batch::new();
        b.remove("first").remove("second");
        let err = s.apply(b).unwrap_err();
        assert_eq!(
            err,
            BatchError::KeyNotFound {
                key: "first".into(),
                index: 0
            }
        );
    }

    #[test]
    fn failed_batch_does_not_trigger_sweep() {
        // A large failing batch must not drop expired entries or otherwise touch the store.
        let (mut s, clock) = store();
        for i in 0..10 {
            s.set_with_ttl(format!("t{i}"), b"v".to_vec(), Duration::from_millis(1));
        }
        clock.advance_millis(1);
        let before = snapshot(&s);
        let mut b = Batch::new();
        for i in 0..1_000 {
            b.put(format!("p{i}"), b"v".to_vec());
        }
        b.remove("missing");
        assert!(s.apply(b).is_err());
        assert_eq!(snapshot(&s), before);
    }

    #[test]
    fn large_batch_survives_sweeps_during_apply() {
        let (mut s, _) = store();
        let mut b = Batch::new();
        for i in 0..1_000 {
            b.put(format!("k{i}"), vec![(i % 256) as u8]);
        }
        b.remove("k0");
        s.apply(b).unwrap();
        assert_eq!(s.len(), 999);
        assert_eq!(s.get("k999"), Some(vec![(999 % 256) as u8]));
    }

    #[test]
    fn error_is_a_std_error() {
        let err: Box<dyn std::error::Error> = Box::new(BatchError::KeyNotFound {
            key: "k".into(),
            index: 0,
        });
        assert!(err.to_string().contains("no live value"));
    }
}
