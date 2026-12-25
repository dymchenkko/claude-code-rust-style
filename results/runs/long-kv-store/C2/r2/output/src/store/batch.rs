//! All-or-nothing groups of changes.

use std::backtrace::Backtrace;
use std::collections::HashMap;
use std::error::Error as StdError;
use std::fmt;

use super::Store;
use crate::clock::Clock;

/// A list of changes to apply to a [`Store`] all at once with [`Store::apply`].
///
/// Changes are applied in the order they were added, so a later change to a
/// key sees the effect of earlier ones in the same batch.
///
/// # Examples
///
/// ```
/// use kvlite::{Batch, Store};
/// use kvlite::clock::SystemClock;
///
/// let mut store = Store::new(SystemClock);
/// store.set("from", b"10".to_vec());
///
/// let mut batch = Batch::new();
/// batch.remove("from");
/// batch.put("to", b"10".to_vec());
/// store.apply(batch)?;
///
/// assert_eq!(store.get("from"), None);
/// assert_eq!(store.get("to"), Some(b"10".to_vec()));
/// # Ok::<(), kvlite::ApplyError>(())
/// ```
#[derive(Clone, Default)]
pub struct Batch {
    ops: Vec<Op>,
}

#[derive(Clone)]
enum Op {
    Put { key: String, value: Vec<u8> },
    Remove { key: String },
}

impl Op {
    fn key(&self) -> &str {
        match self {
            Self::Put { key, .. } | Self::Remove { key } => key,
        }
    }
}

impl Batch {
    /// Creates an empty batch.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a change that stores `value` under `key` with no expiry,
    /// replacing any existing value and expiry, like [`Store::set`].
    pub fn put(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.ops.push(Op::Put { key: key.into(), value: value.into() });
    }

    /// Adds a change that removes `key`.
    ///
    /// When the batch is applied, `key` must hold a live value at this point
    /// in the batch (either already in the store or put earlier in the same
    /// batch), otherwise the whole batch fails.
    pub fn remove(&mut self, key: impl Into<String>) {
        self.ops.push(Op::Remove { key: key.into() });
    }

    /// Returns the number of changes in the batch.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// Returns `true` if the batch holds no changes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }
}

/// Values may be sensitive, so only the number of changes is shown.
impl fmt::Debug for Batch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Batch").field("changes", &self.ops.len()).finish_non_exhaustive()
    }
}

impl<C: Clock> Store<C> {
    /// Applies every change in `batch`, in order, or none of them.
    ///
    /// The whole batch is evaluated at a single instant, so a key cannot
    /// expire partway through. An empty batch always succeeds.
    ///
    /// # Errors
    ///
    /// Returns an [`ApplyError`] if a [`Batch::remove`] targets a key with no
    /// live value at that point in the batch. The store is then left
    /// unchanged, and the error names the key and gives back the batch.
    ///
    /// # Examples
    ///
    /// ```
    /// use kvlite::{Batch, Store};
    /// use kvlite::clock::SystemClock;
    ///
    /// let mut store = Store::new(SystemClock);
    /// let mut batch = Batch::new();
    /// batch.put("a", b"1".to_vec());
    /// batch.remove("missing");
    ///
    /// let err = store.apply(batch).unwrap_err();
    /// assert_eq!(err.key(), "missing");
    /// assert_eq!(store.get("a"), None); // Nothing was applied.
    /// ```
    pub fn apply(&mut self, batch: Batch) -> Result<(), ApplyError> {
        let now = self.clock.now_millis();

        // Validate first, without touching the store, by tracking how earlier
        // changes in the batch affect whether each key is live.
        let mut live_in_batch: HashMap<&str, bool> = HashMap::new();
        for (index, op) in batch.ops.iter().enumerate() {
            let key = op.key();
            match op {
                Op::Put { .. } => {
                    live_in_batch.insert(key, true);
                }
                Op::Remove { .. } => {
                    let live = live_in_batch.get(key).copied().unwrap_or_else(|| {
                        self.entries.get(key).is_some_and(|entry| entry.is_live(now))
                    });
                    if !live {
                        return Err(ApplyError::missing_key(index, batch));
                    }
                    live_in_batch.insert(key, false);
                }
            }
        }

        // Every change is now known to succeed, so applying cannot fail halfway.
        for op in batch.ops {
            match op {
                Op::Put { key, value } => self.insert(key, value, None),
                Op::Remove { key } => {
                    self.entries.remove(&key);
                }
            }
        }
        Ok(())
    }
}

/// An error returned by [`Store::apply`] when a batch could not be applied.
///
/// The store is unchanged when this is returned. The rejected batch can be
/// recovered with [`ApplyError::into_batch`].
pub struct ApplyError {
    index: usize,
    batch: Batch,
    backtrace: Backtrace,
}

impl ApplyError {
    fn missing_key(index: usize, batch: Batch) -> Self {
        Self { index, batch, backtrace: Backtrace::capture() }
    }

    /// The key whose removal failed because it had no live value.
    #[must_use]
    pub fn key(&self) -> &str {
        self.batch.ops[self.index].key()
    }

    /// The position of the failing change within the batch, counting from 0.
    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }

    /// Returns the rejected batch, unchanged, so it can be fixed or retried.
    #[must_use]
    pub fn into_batch(self) -> Batch {
        self.batch
    }

    /// Where the error was created. Empty unless backtraces are enabled,
    /// e.g. with `RUST_BACKTRACE=1`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "batch not applied: change {} removes key {:?}, which has no live value",
            self.index,
            self.key()
        )
    }
}

impl fmt::Debug for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ApplyError")
            .field("index", &self.index)
            .field("key", &self.key())
            .field("batch", &self.batch)
            .field("backtrace", &self.backtrace)
            .finish()
    }
}

impl StdError for ApplyError {}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::clock::ManualClock;

    fn store() -> (ManualClock, Store<ManualClock>) {
        let clock = ManualClock::new();
        (clock.clone(), Store::new(clock))
    }

    /// Every live key and value, sorted, to compare whole-store state.
    fn snapshot(store: &Store<ManualClock>) -> Vec<(String, Vec<u8>, Option<u64>)> {
        let mut all: Vec<_> =
            store.entries.iter().map(|(k, e)| (k.clone(), e.value.clone(), e.expires_at)).collect();
        all.sort();
        all
    }

    #[test]
    fn empty_batch_succeeds_and_changes_nothing() {
        let (_, mut store) = store();
        store.set("k", b"v".to_vec());
        let before = snapshot(&store);
        store.apply(Batch::new()).unwrap();
        assert_eq!(snapshot(&store), before);
    }

    #[test]
    fn applies_puts_and_removes() {
        let (_, mut store) = store();
        store.set("old", b"x".to_vec());

        let mut batch = Batch::new();
        batch.put("a", b"1".to_vec());
        batch.put("b", b"2".to_vec());
        batch.remove("old");
        assert_eq!(batch.len(), 3);
        store.apply(batch).unwrap();

        assert_eq!(store.get("a"), Some(b"1".to_vec()));
        assert_eq!(store.get("b"), Some(b"2".to_vec()));
        assert_eq!(store.get("old"), None);
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn later_put_to_same_key_wins() {
        let (_, mut store) = store();
        let mut batch = Batch::new();
        batch.put("k", b"1".to_vec());
        batch.put("k", b"2".to_vec());
        store.apply(batch).unwrap();
        assert_eq!(store.get("k"), Some(b"2".to_vec()));
    }

    #[test]
    fn put_clears_existing_ttl() {
        let (clock, mut store) = store();
        store.set_with_ttl("k", b"old".to_vec(), Duration::from_millis(10));
        let mut batch = Batch::new();
        batch.put("k", b"new".to_vec());
        store.apply(batch).unwrap();
        clock.advance_millis(1_000);
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn remove_of_key_put_earlier_in_batch_succeeds() {
        let (_, mut store) = store();
        let mut batch = Batch::new();
        batch.put("k", b"v".to_vec());
        batch.remove("k");
        store.apply(batch).unwrap();
        assert_eq!(store.get("k"), None);
        assert!(store.entries.is_empty());
    }

    #[test]
    fn put_after_remove_restores_key() {
        let (_, mut store) = store();
        store.set("k", b"old".to_vec());
        let mut batch = Batch::new();
        batch.remove("k");
        batch.put("k", b"new".to_vec());
        store.apply(batch).unwrap();
        assert_eq!(store.get("k"), Some(b"new".to_vec()));
    }

    #[test]
    fn remove_of_missing_key_fails_and_changes_nothing() {
        let (_, mut store) = store();
        store.set("keep", b"v".to_vec());
        store.set("doomed", b"v".to_vec());
        let before = snapshot(&store);

        let mut batch = Batch::new();
        batch.put("new", b"1".to_vec());
        batch.put("keep", b"changed".to_vec());
        batch.remove("doomed");
        batch.remove("missing");
        batch.put("after", b"2".to_vec());

        let err = store.apply(batch).unwrap_err();
        assert_eq!(err.key(), "missing");
        assert_eq!(err.index(), 3);
        assert_eq!(snapshot(&store), before);
    }

    #[test]
    fn remove_of_expired_key_fails_and_keeps_expired_entry() {
        let (clock, mut store) = store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(5));
        clock.advance_millis(5);
        let before = snapshot(&store);

        let mut batch = Batch::new();
        batch.remove("k");
        let err = store.apply(batch).unwrap_err();
        assert_eq!(err.key(), "k");
        assert_eq!(snapshot(&store), before);
    }

    #[test]
    fn remove_of_live_ttl_key_succeeds() {
        let (clock, mut store) = store();
        store.set_with_ttl("k", b"v".to_vec(), Duration::from_millis(5));
        clock.advance_millis(4);
        let mut batch = Batch::new();
        batch.remove("k");
        store.apply(batch).unwrap();
        assert!(store.entries.is_empty());
    }

    #[test]
    fn removing_same_key_twice_fails_on_second() {
        let (_, mut store) = store();
        store.set("k", b"v".to_vec());
        let mut batch = Batch::new();
        batch.remove("k");
        batch.remove("k");

        let err = store.apply(batch).unwrap_err();
        assert_eq!(err.key(), "k");
        assert_eq!(err.index(), 1);
        assert_eq!(store.get("k"), Some(b"v".to_vec()));
    }

    #[test]
    fn first_failing_remove_is_reported() {
        let (_, mut store) = store();
        let mut batch = Batch::new();
        batch.remove("first");
        batch.remove("second");
        let err = store.apply(batch).unwrap_err();
        assert_eq!(err.key(), "first");
        assert_eq!(err.index(), 0);
    }

    #[test]
    fn rejected_batch_can_be_recovered_and_retried() {
        let (_, mut store) = store();
        let mut batch = Batch::new();
        batch.put("a", b"1".to_vec());
        batch.remove("b");

        let batch = store.apply(batch).unwrap_err().into_batch();
        assert_eq!(batch.len(), 2);

        store.set("b", b"2".to_vec());
        store.apply(batch).unwrap();
        assert_eq!(store.get("a"), Some(b"1".to_vec()));
        assert_eq!(store.get("b"), None);
    }

    #[test]
    fn error_message_names_key_and_debug_hides_values() {
        let (_, mut store) = store();
        let mut batch = Batch::new();
        batch.put("a", b"secret".to_vec());
        batch.remove("odd \"key\"");
        let err = store.apply(batch).unwrap_err();

        let shown = err.to_string();
        assert!(shown.contains(r#""odd \"key\"""#), "{shown}");
        assert!(shown.contains("change 1"), "{shown}");
        let debug = format!("{err:?}");
        // `Vec<u8>` debug-prints as numbers; b"secret" starts with 115, 101.
        assert!(!debug.contains("secret") && !debug.contains("115, 101"), "{debug}");
    }

    #[test]
    fn batch_and_error_are_send_sync() {
        fn check<T: Send + Sync + 'static>() {}
        check::<Batch>();
        check::<ApplyError>();
    }
}
