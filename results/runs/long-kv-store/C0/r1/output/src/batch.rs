//! Atomic groups of changes.

use std::collections::HashMap;
use std::fmt;

use crate::clock::Clock;
use crate::store::{Entry, Store};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Put(String, Vec<u8>),
    Remove(String),
}

/// An ordered list of changes for [`Store::apply`] to apply all together.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    ops: Vec<Op>,
}

impl Batch {
    /// Creates an empty batch.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a change that stores `value` under `key` with no expiry, the same
    /// as [`Store::set`].
    pub fn put(&mut self, key: impl Into<String>, value: Vec<u8>) -> &mut Self {
        self.ops.push(Op::Put(key.into(), value));
        self
    }

    /// Adds a change that removes `key`. When applied, the key must have a
    /// live value at that point in the batch, or the whole batch fails.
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
pub enum ApplyError {
    /// A remove targeted a key with no live value at that point in the batch:
    /// it was missing or expired in the store, or an earlier change in the
    /// same batch had already removed it.
    KeyNotFound {
        /// The key that could not be removed.
        key: String,
        /// Position of the failing change in the batch, counting from 0.
        index: usize,
    },
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyNotFound { key, index } => {
                write!(
                    f,
                    "batch change {index}: cannot remove {key:?}: no live value"
                )
            }
        }
    }
}

impl std::error::Error for ApplyError {}

impl<C: Clock> Store<C> {
    /// Applies every change in `batch` in order, or none of them.
    ///
    /// Each change sees the effect of the earlier ones, so putting a key and
    /// then removing it in the same batch succeeds. On error the store is
    /// left exactly as it was. The whole batch is judged at a single instant,
    /// so no key can expire part-way through.
    pub fn apply(&mut self, batch: Batch) -> Result<(), ApplyError> {
        let now = self.clock.now_millis();

        // Check everything before touching the store. `overlay` records
        // whether each key the batch has touched so far is live.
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
                        return Err(ApplyError::KeyNotFound {
                            key: key.clone(),
                            index,
                        });
                    }
                    overlay.insert(key, false);
                }
            }
        }

        // Every change is known to succeed; nothing below can fail.
        for op in batch.ops {
            match op {
                Op::Put(key, value) => {
                    self.entries.insert(
                        key,
                        Entry {
                            value,
                            expires_at: None,
                        },
                    );
                }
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

    /// All stored entries (including expired ones), sorted, for comparing
    /// store state exactly.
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
    fn applies_puts_and_removes() {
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
    fn empty_batch_is_a_no_op() {
        let (mut s, _) = store();
        s.set("a", b"1".to_vec());
        let before = snapshot(&s);
        assert!(Batch::new().is_empty());
        s.apply(Batch::new()).unwrap();
        assert_eq!(snapshot(&s), before);
    }

    #[test]
    fn changes_apply_in_order() {
        let (mut s, _) = store();
        let mut b = Batch::new();
        b.put("k", b"1".to_vec()).put("k", b"2".to_vec());
        s.apply(b).unwrap();
        assert_eq!(s.get("k"), Some(b"2".to_vec()));

        let mut b = Batch::new();
        b.remove("k").put("k", b"3".to_vec());
        s.apply(b).unwrap();
        assert_eq!(s.get("k"), Some(b"3".to_vec()));
    }

    #[test]
    fn remove_sees_put_earlier_in_same_batch() {
        let (mut s, _) = store();
        let mut b = Batch::new();
        b.put("new", b"1".to_vec()).remove("new");
        s.apply(b).unwrap();
        assert_eq!(s.get("new"), None);
        assert_eq!(s.entries.len(), 0);
    }

    #[test]
    fn put_clears_existing_ttl() {
        let (mut s, c) = store();
        s.set_with_ttl("k", b"1".to_vec(), Duration::from_secs(1));
        let mut b = Batch::new();
        b.put("k", b"2".to_vec());
        s.apply(b).unwrap();
        c.advance_millis(10_000);
        assert_eq!(s.get("k"), Some(b"2".to_vec()));
    }

    #[test]
    fn put_revives_expired_key_for_later_remove() {
        let (mut s, c) = store();
        s.set_with_ttl("k", b"1".to_vec(), Duration::from_secs(1));
        c.advance_millis(1_000);
        let mut b = Batch::new();
        b.put("k", b"2".to_vec()).remove("k");
        s.apply(b).unwrap();
        assert_eq!(s.get("k"), None);
    }

    fn assert_rejected(s: &mut Store<ManualClock>, b: Batch, key: &str, index: usize) {
        let before = snapshot(s);
        let err = s.apply(b).unwrap_err();
        assert_eq!(
            err,
            ApplyError::KeyNotFound {
                key: key.to_string(),
                index
            }
        );
        assert_eq!(snapshot(s), before, "store must be unchanged");
    }

    #[test]
    fn remove_of_missing_key_fails_and_changes_nothing() {
        let (mut s, _) = store();
        s.set("keep", b"k".to_vec());
        s.set("victim", b"v".to_vec());
        let mut b = Batch::new();
        b.put("keep", b"changed".to_vec())
            .put("added", b"a".to_vec())
            .remove("victim")
            .remove("ghost")
            .put("after", b"z".to_vec());
        assert_rejected(&mut s, b, "ghost", 3);
        assert_eq!(s.get("keep"), Some(b"k".to_vec()));
        assert_eq!(s.get("victim"), Some(b"v".to_vec()));
        assert_eq!(s.get("added"), None);
    }

    #[test]
    fn remove_of_expired_key_fails() {
        let (mut s, c) = store();
        s.set_with_ttl("k", b"1".to_vec(), Duration::from_secs(1));
        c.advance_millis(1_000);
        let mut b = Batch::new();
        b.put("x", b"1".to_vec()).remove("k");
        assert_rejected(&mut s, b, "k", 1);
        // The expired entry is not cleaned up by a failed batch either.
        assert_eq!(s.entries.len(), 1);
    }

    #[test]
    fn second_remove_of_same_key_fails() {
        let (mut s, _) = store();
        s.set("k", b"1".to_vec());
        let mut b = Batch::new();
        b.remove("k").remove("k");
        assert_rejected(&mut s, b, "k", 1);
        assert_eq!(s.get("k"), Some(b"1".to_vec()));
    }

    #[test]
    fn put_then_remove_twice_fails() {
        let (mut s, _) = store();
        let mut b = Batch::new();
        b.put("k", b"1".to_vec()).remove("k").remove("k");
        assert_rejected(&mut s, b, "k", 2);
    }

    #[test]
    fn first_failing_remove_is_reported() {
        let (mut s, _) = store();
        let mut b = Batch::new();
        b.remove("first").remove("second");
        assert_rejected(&mut s, b, "first", 0);
    }

    #[test]
    fn error_names_the_key() {
        let err = ApplyError::KeyNotFound {
            key: "user:42".into(),
            index: 3,
        };
        let msg = err.to_string();
        assert!(msg.contains("\"user:42\"") && msg.contains('3'), "{msg}");
    }
}
