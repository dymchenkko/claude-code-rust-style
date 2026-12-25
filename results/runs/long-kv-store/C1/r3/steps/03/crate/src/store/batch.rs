//! Atomic batches of changes to a [`Store`].

use std::collections::HashMap;
use std::{error, fmt};

use super::{Entry, Store};
use crate::clock::Clock;

/// A sequence of changes to apply to a [`Store`] all at once.
///
/// Changes take effect in the order they were added, and only when the batch
/// is passed to [`Store::apply`].
///
/// # Examples
///
/// ```
/// use kvlite::clock::ManualClock;
/// use kvlite::{Batch, Store};
///
/// let mut store = Store::new(ManualClock::new());
/// store.set("old", b"1".to_vec());
///
/// let mut batch = Batch::new();
/// batch.put("new", b"2".to_vec());
/// batch.remove("old");
/// store.apply(batch).unwrap();
///
/// assert_eq!(store.get("old"), None);
/// assert_eq!(store.get("new"), Some(b"2".to_vec()));
/// ```
#[derive(Debug, Clone, Default)]
pub struct Batch {
    ops: Vec<Op>,
}

#[derive(Debug, Clone)]
enum Op {
    Put { key: String, value: Vec<u8> },
    Remove { key: String },
}

impl Batch {
    /// Creates an empty batch.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a change that stores `value` under `key` with no expiry, like
    /// [`Store::set`].
    pub fn put(&mut self, key: impl Into<String>, value: Vec<u8>) {
        self.ops.push(Op::Put {
            key: key.into(),
            value,
        });
    }

    /// Adds a change that removes the value under `key`.
    ///
    /// When the batch is applied, `key` must have a live value at this point
    /// in the batch, either already in the store or from an earlier
    /// [`Batch::put`]; otherwise the whole batch fails.
    pub fn remove(&mut self, key: impl Into<String>) {
        self.ops.push(Op::Remove { key: key.into() });
    }
}

/// An error returned by [`Store::apply`]. The store is left unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ApplyError {
    /// A [`Batch::remove`] named a key with no live value at that point in
    /// the batch.
    MissingKey {
        /// The key that had no live value.
        key: String,
        /// The zero-based position of the failing change within the batch.
        index: usize,
    },
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingKey { key, index } => {
                write!(
                    f,
                    "batch change {index} removes key {key:?}, which has no live value"
                )
            }
        }
    }
}

impl error::Error for ApplyError {}

impl<C: Clock> Store<C> {
    /// Applies every change in `batch`, in order, or none of them.
    ///
    /// All changes are evaluated at a single instant, so no value expires
    /// partway through a batch.
    ///
    /// # Errors
    ///
    /// Returns [`ApplyError::MissingKey`] if a removal names a key with no
    /// live value at that point in the batch. The store is then unchanged.
    pub fn apply(&mut self, batch: Batch) -> Result<(), ApplyError> {
        let now = self.clock.now_millis();
        self.validate(&batch, now)?;
        // Validation succeeded, so every removal below has a live value.
        for op in batch.ops {
            match op {
                Op::Put { key, value } => {
                    self.entries.insert(
                        key,
                        Entry {
                            value,
                            expires_at: None,
                        },
                    );
                }
                Op::Remove { key } => {
                    self.entries.remove(&key);
                }
            }
        }
        Ok(())
    }

    /// Checks that `batch` would succeed at time `now`, without changing the
    /// store.
    fn validate(&self, batch: &Batch, now: u64) -> Result<(), ApplyError> {
        // Liveness of keys already touched by earlier changes in the batch.
        let mut live_after: HashMap<&str, bool> = HashMap::new();
        for (index, op) in batch.ops.iter().enumerate() {
            match op {
                Op::Put { key, .. } => {
                    live_after.insert(key, true);
                }
                Op::Remove { key } => {
                    let is_live = live_after.get(key.as_str()).copied().unwrap_or_else(|| {
                        self.entries
                            .get(key)
                            .is_some_and(|entry| entry.is_live(now))
                    });
                    if !is_live {
                        return Err(ApplyError::MissingKey {
                            key: key.clone(),
                            index,
                        });
                    }
                    live_after.insert(key, false);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::clock::ManualClock;

    fn new_store() -> (ManualClock, Store<ManualClock>) {
        let clock = ManualClock::new();
        let store = Store::new(clock.clone());
        (clock, store)
    }

    /// Returns the store's raw contents, including expired entries, in a
    /// comparable form.
    fn snapshot(store: &Store<ManualClock>) -> Vec<(String, Vec<u8>, Option<u64>)> {
        let mut contents: Vec<_> = store
            .entries
            .iter()
            .map(|(key, entry)| (key.clone(), entry.value.clone(), entry.expires_at))
            .collect();
        contents.sort();
        contents
    }

    fn missing(key: &str, index: usize) -> Result<(), ApplyError> {
        Err(ApplyError::MissingKey {
            key: key.to_owned(),
            index,
        })
    }

    #[test]
    fn empty_batch_succeeds_and_changes_nothing() {
        let (_, mut store) = new_store();
        store.set("k", b"v".to_vec());
        let before = snapshot(&store);
        assert_eq!(store.apply(Batch::new()), Ok(()));
        assert_eq!(snapshot(&store), before);
    }

    #[test]
    fn puts_are_applied() {
        let (_, mut store) = new_store();
        let mut batch = Batch::new();
        batch.put("a", b"1".to_vec());
        batch.put(String::from("b"), b"2".to_vec());
        assert_eq!(store.apply(batch), Ok(()));
        assert_eq!(store.get("a"), Some(b"1".to_vec()));
        assert_eq!(store.get("b"), Some(b"2".to_vec()));
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn put_replaces_value_and_clears_ttl() {
        let (clock, mut store) = new_store();
        store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        let mut batch = Batch::new();
        batch.put("k", b"new".to_vec());
        store.apply(batch).unwrap();
        clock.advance_millis(1_000);
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn removes_are_applied() {
        let (_, mut store) = new_store();
        store.set("a", b"1".to_vec());
        store.set("b", b"2".to_vec());
        let mut batch = Batch::new();
        batch.remove("a");
        assert_eq!(store.apply(batch), Ok(()));
        assert_eq!(store.get("a"), None);
        assert_eq!(store.get("b"), Some(b"2".to_vec()));
    }

    #[test]
    fn later_puts_win() {
        let (_, mut store) = new_store();
        let mut batch = Batch::new();
        batch.put("k", b"1".to_vec());
        batch.put("k", b"2".to_vec());
        store.apply(batch).unwrap();
        assert_eq!(store.get("k"), Some(b"2".to_vec()));
    }

    #[test]
    fn remove_of_key_put_earlier_in_batch_succeeds() {
        let (_, mut store) = new_store();
        let mut batch = Batch::new();
        batch.put("k", b"v".to_vec());
        batch.remove("k");
        assert_eq!(store.apply(batch), Ok(()));
        assert_eq!(store.get("k"), None);
        assert!(store.is_empty());
    }

    #[test]
    fn put_after_remove_restores_key() {
        let (_, mut store) = new_store();
        store.set("k", b"old".to_vec());
        let mut batch = Batch::new();
        batch.remove("k");
        batch.put("k", b"new".to_vec());
        assert_eq!(store.apply(batch), Ok(()));
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn remove_of_missing_key_fails() {
        let (_, mut store) = new_store();
        let mut batch = Batch::new();
        batch.remove("missing");
        assert_eq!(store.apply(batch), missing("missing", 0));
    }

    #[test]
    fn remove_of_expired_key_fails() {
        let (clock, mut store) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        let mut batch = Batch::new();
        batch.remove("k");
        assert_eq!(store.apply(batch), missing("k", 0));
    }

    #[test]
    fn remove_of_unexpired_ttl_key_succeeds() {
        let (clock, mut store) = new_store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(10));
        clock.advance_millis(9);
        let mut batch = Batch::new();
        batch.remove("k");
        assert_eq!(store.apply(batch), Ok(()));
        assert_eq!(store.get("k"), None);
    }

    #[test]
    fn removing_same_key_twice_fails_on_second_remove() {
        let (_, mut store) = new_store();
        store.set("k", b"v".to_vec());
        let mut batch = Batch::new();
        batch.remove("k");
        batch.remove("k");
        assert_eq!(store.apply(batch), missing("k", 1));
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn failed_batch_leaves_store_unchanged() {
        let (clock, mut store) = new_store();
        store.set("keep", b"1".to_vec());
        store.set("doomed", b"2".to_vec());
        store.set_with_ttl("ttl", b"3".to_vec(), Duration::from_millis(100));
        store.set_with_ttl("expired", b"4".to_vec(), Duration::from_millis(10));
        clock.advance_millis(10);
        let before = snapshot(&store);

        // Every kind of change precedes the failing removal.
        let mut batch = Batch::new();
        batch.put("keep", b"changed".to_vec());
        batch.put("added", b"5".to_vec());
        batch.remove("doomed");
        batch.put("ttl", b"changed".to_vec());
        batch.remove("expired");
        batch.put("after", b"6".to_vec());
        assert_eq!(store.apply(batch), missing("expired", 4));

        assert_eq!(snapshot(&store), before);
        assert_eq!(store.get("keep"), Some(b"1".to_vec()));
        assert_eq!(store.get("doomed"), Some(b"2".to_vec()));
        assert_eq!(store.get("added"), None);
        assert_eq!(store.get("after"), None);
        clock.advance_millis(90);
        assert_eq!(
            store.get("ttl"),
            None,
            "ttl entry should keep its original expiry"
        );
    }

    #[test]
    fn first_failing_remove_is_reported() {
        let (_, mut store) = new_store();
        let mut batch = Batch::new();
        batch.put("a", b"1".to_vec());
        batch.remove("first");
        batch.remove("second");
        assert_eq!(store.apply(batch), missing("first", 1));
    }

    #[test]
    fn store_is_usable_after_failed_batch() {
        let (_, mut store) = new_store();
        let mut failing = Batch::new();
        failing.put("k", b"v".to_vec());
        failing.remove("missing");
        assert!(store.apply(failing).is_err());

        let mut batch = Batch::new();
        batch.put("k", b"v".to_vec());
        assert_eq!(store.apply(batch), Ok(()));
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn batch_can_be_cloned_and_reused() {
        let (_, mut store) = new_store();
        store.set("k", b"v".to_vec());
        let mut batch = Batch::new();
        batch.remove("k");
        assert_eq!(store.apply(batch.clone()), Ok(()));
        assert_eq!(store.apply(batch), missing("k", 0));
    }

    #[test]
    fn error_message_names_the_key() {
        let err = ApplyError::MissingKey {
            key: "user:42".to_owned(),
            index: 3,
        };
        let message = err.to_string();
        assert!(message.contains("\"user:42\""), "{message}");
        assert!(message.contains('3'), "{message}");
    }
}
