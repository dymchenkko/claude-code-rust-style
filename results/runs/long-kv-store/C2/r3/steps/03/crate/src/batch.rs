//! Groups of changes that are applied to a [`Store`] all at once or not at all.

use std::backtrace::Backtrace;
use std::collections::HashMap;
use std::fmt;

use crate::clock::Clock;
use crate::store::{Entry, Store};

/// One change in a [`Batch`].
enum Op {
    Put { key: String, value: Vec<u8> },
    Remove { key: String },
}

impl Op {
    fn key(&self) -> &str {
        match self {
            Op::Put { key, .. } | Op::Remove { key } => key,
        }
    }
}

/// A list of changes to apply to a [`Store`] with [`Store::apply`].
///
/// Changes are applied in the order they were added, and either all of them
/// take effect or none do.
///
/// # Examples
///
/// ```
/// use kvlite::{Batch, Store};
/// use kvlite::clock::SystemClock;
///
/// let mut store = Store::new(SystemClock);
/// store.set("old", b"1".to_vec());
///
/// let mut batch = Batch::new();
/// batch.put("new", b"2".to_vec());
/// batch.remove("old");
/// store.apply(batch).unwrap();
///
/// assert_eq!(store.get("new"), Some(b"2".to_vec()));
/// assert_eq!(store.get("old"), None);
/// ```
#[derive(Default)]
pub struct Batch {
    ops: Vec<Op>,
}

impl Batch {
    /// Creates an empty batch.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a change that stores `value` under `key` with no expiry.
    ///
    /// Like [`Store::set`], this replaces any existing value and expiry.
    pub fn put(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.ops.push(Op::Put {
            key: key.into(),
            value: value.into(),
        });
    }

    /// Adds a change that removes `key`.
    ///
    /// When the batch is applied, `key` must have a live value at this point
    /// in the batch: either in the store, or from an earlier
    /// [`put`](Self::put) in the same batch. Otherwise the whole batch fails.
    pub fn remove(&mut self, key: impl Into<String>) {
        self.ops.push(Op::Remove { key: key.into() });
    }

    /// Returns the number of changes in the batch.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// Returns `true` if the batch contains no changes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }
}

impl fmt::Debug for Batch {
    // Keys and values may be sensitive, so only the size is shown.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Batch")
            .field("len", &self.ops.len())
            .finish_non_exhaustive()
    }
}

impl<C: Clock> Store<C> {
    /// Applies every change in `batch`, in order, or none of them.
    ///
    /// All changes see the store at a single instant: a value that is live
    /// when `apply` starts does not expire partway through the batch.
    ///
    /// # Errors
    ///
    /// Returns an [`ApplyError`] if a [`remove`](Batch::remove) names a key
    /// with no live value at that point in the batch. The store is then left
    /// exactly as it was. The error reports the key and the position of the
    /// failing change, and gives the batch back through
    /// [`into_batch`](ApplyError::into_batch).
    pub fn apply(&mut self, batch: Batch) -> Result<(), ApplyError> {
        let now = self.clock.now_millis();

        // First pass: check every change without modifying the store. `overlay`
        // records whether each key touched so far is live after the changes
        // checked so far.
        let mut overlay: HashMap<&str, bool> = HashMap::new();
        let mut failed_at = None;
        for (index, op) in batch.ops.iter().enumerate() {
            let key = op.key();
            match op {
                Op::Put { .. } => {
                    overlay.insert(key, true);
                }
                Op::Remove { .. } => {
                    let live = overlay
                        .get(key)
                        .copied()
                        .unwrap_or_else(|| self.entries.get(key).is_some_and(|e| e.is_live(now)));
                    if !live {
                        failed_at = Some(index);
                        break;
                    }
                    overlay.insert(key, false);
                }
            }
        }
        drop(overlay);
        if let Some(index) = failed_at {
            return Err(ApplyError::new(batch, index));
        }

        // Second pass: every change is known to succeed.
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
}

/// An error from [`Store::apply`]: a change removed a key that had no live value.
///
/// No change in the batch was applied.
///
/// The key is available from [`key`](Self::key) but is deliberately left out
/// of the `Display` and `Debug` output, since keys may be sensitive and errors
/// are often logged.
pub struct ApplyError {
    batch: Batch,
    index: usize,
    backtrace: Backtrace,
}

impl ApplyError {
    fn new(batch: Batch, index: usize) -> Self {
        Self {
            batch,
            index,
            backtrace: Backtrace::capture(),
        }
    }

    /// The key that had no live value to remove.
    #[must_use]
    pub fn key(&self) -> &str {
        self.batch.ops[self.index].key()
    }

    /// The zero-based position of the failing change within the batch.
    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }

    /// Returns the batch, unchanged, so it can be inspected, fixed, or retried.
    #[must_use]
    pub fn into_batch(self) -> Batch {
        self.batch
    }
}

impl fmt::Debug for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}\n\nBacktrace:\n{}", self.backtrace)
    }
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "batch not applied: change {} of {} removes a key with no live value",
            self.index,
            self.batch.len()
        )
    }
}

impl std::error::Error for ApplyError {}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::clock::ManualClock;

    fn store() -> (ManualClock, Store<ManualClock>) {
        let clock = ManualClock::new();
        (clock.clone(), Store::new(clock))
    }

    /// The full contents of a store, including expired entries and expiry times.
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
    fn empty_batch_succeeds() {
        let (_, mut s) = store();
        s.set("a", b"1".to_vec());
        let before = snapshot(&s);
        s.apply(Batch::new()).unwrap();
        assert_eq!(snapshot(&s), before);
    }

    #[test]
    fn puts_and_removes_are_applied() {
        let (_, mut s) = store();
        s.set("a", b"1".to_vec());
        s.set("b", b"2".to_vec());
        let mut b = Batch::new();
        b.put("c", b"3".to_vec());
        b.remove("a");
        b.put("b", b"22".to_vec());
        s.apply(b).unwrap();
        assert_eq!(s.get("a"), None);
        assert_eq!(s.get("b"), Some(b"22".to_vec()));
        assert_eq!(s.get("c"), Some(b"3".to_vec()));
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn later_changes_win() {
        let (_, mut s) = store();
        let mut b = Batch::new();
        b.put("k", b"1".to_vec());
        b.put("k", b"2".to_vec());
        s.apply(b).unwrap();
        assert_eq!(s.get("k"), Some(b"2".to_vec()));
    }

    #[test]
    fn remove_can_target_earlier_put() {
        let (_, mut s) = store();
        let mut b = Batch::new();
        b.put("k", b"v".to_vec());
        b.remove("k");
        s.apply(b).unwrap();
        assert_eq!(s.get("k"), None);
        assert_eq!(s.entries.len(), 0);
    }

    #[test]
    fn put_after_remove_restores() {
        let (_, mut s) = store();
        s.set("k", b"old".to_vec());
        let mut b = Batch::new();
        b.remove("k");
        b.put("k", b"new".to_vec());
        s.apply(b).unwrap();
        assert_eq!(s.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn put_clears_existing_ttl() {
        let (clock, mut s) = store();
        s.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        let mut b = Batch::new();
        b.put("k", b"new".to_vec());
        s.apply(b).unwrap();
        clock.advance_millis(1_000);
        assert_eq!(s.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn remove_missing_key_fails_and_changes_nothing() {
        let (_, mut s) = store();
        s.set("a", b"1".to_vec());
        s.set("b", b"2".to_vec());
        let before = snapshot(&s);

        let mut b = Batch::new();
        b.put("a", b"changed".to_vec());
        b.remove("b");
        b.put("new", b"x".to_vec());
        b.remove("missing");
        b.put("after", b"y".to_vec());
        let err = s.apply(b).unwrap_err();

        assert_eq!(err.key(), "missing");
        assert_eq!(err.index(), 3);
        assert_eq!(snapshot(&s), before);
    }

    #[test]
    fn remove_expired_key_fails_and_changes_nothing() {
        let (clock, mut s) = store();
        s.set_with_ttl("gone", b"v".to_vec(), Duration::from_millis(5));
        s.set("keep", b"v".to_vec());
        clock.advance_millis(5);
        let before = snapshot(&s);

        let mut b = Batch::new();
        b.remove("keep");
        b.remove("gone");
        let err = s.apply(b).unwrap_err();

        assert_eq!(err.key(), "gone");
        assert_eq!(err.index(), 1);
        // Even the expired entry itself is untouched.
        assert_eq!(snapshot(&s), before);
    }

    #[test]
    fn removing_same_key_twice_fails_on_second() {
        let (_, mut s) = store();
        s.set("k", b"v".to_vec());
        let mut b = Batch::new();
        b.remove("k");
        b.remove("k");
        let err = s.apply(b).unwrap_err();
        assert_eq!((err.key(), err.index()), ("k", 1));
        assert_eq!(s.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn first_failing_remove_is_reported() {
        let (_, mut s) = store();
        let mut b = Batch::new();
        b.remove("x");
        b.remove("y");
        let err = s.apply(b).unwrap_err();
        assert_eq!((err.key(), err.index()), ("x", 0));
    }

    #[test]
    fn remove_of_live_ttl_key_succeeds() {
        let (clock, mut s) = store();
        s.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(5));
        clock.advance_millis(4);
        let mut b = Batch::new();
        b.remove("k");
        s.apply(b).unwrap();
        assert_eq!(s.entries.len(), 0);
    }

    #[test]
    fn failed_batch_can_be_recovered_and_retried() {
        let (_, mut s) = store();
        let mut b = Batch::new();
        b.put("a", b"1".to_vec());
        b.remove("b");
        let err = s.apply(b).unwrap_err();
        let b = err.into_batch();
        assert_eq!(b.len(), 2);

        s.set("b", b"2".to_vec());
        s.apply(b).unwrap();
        assert_eq!(s.get("a"), Some(b"1".to_vec()));
        assert_eq!(s.get("b"), None);
    }

    #[test]
    fn debug_and_display_do_not_leak_keys_or_values() {
        let (_, mut s) = store();
        let mut b = Batch::new();
        b.put("secret-key", b"secret-value".to_vec());
        b.remove("secret-missing");
        assert!(!format!("{b:?}").contains("secret"));
        let err = s.apply(b).unwrap_err();
        assert_eq!(err.key(), "secret-missing");
        assert!(!err.to_string().contains("secret"), "{err}");
        assert!(!format!("{err:?}").contains("secret"));
        assert!(err.to_string().contains("change 1 of 2"), "{err}");
    }

    #[test]
    fn len_and_is_empty() {
        let mut b = Batch::new();
        assert!(b.is_empty());
        b.put("a", Vec::new());
        b.remove("a");
        assert_eq!(b.len(), 2);
        assert!(!b.is_empty());
    }

    #[test]
    fn types_are_send_sync() {
        fn check<T: Send + Sync + 'static>() {}
        check::<Batch>();
        check::<ApplyError>();
    }
}
