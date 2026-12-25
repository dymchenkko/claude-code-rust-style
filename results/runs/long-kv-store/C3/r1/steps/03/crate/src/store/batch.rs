//! Atomic groups of changes to a [`Store`].

use std::backtrace::{Backtrace, BacktraceStatus};
use std::collections::HashMap;
use std::fmt;

use super::{Entry, Store};
use crate::clock::Clock;

/// One change recorded in a [`Batch`].
#[derive(Clone)]
enum Op {
    Put(String, Vec<u8>),
    Remove(String),
}

/// An ordered list of changes to apply to a [`Store`] all at once.
///
/// Build a batch with [`put`](Self::put) and [`remove`](Self::remove), then
/// hand it to [`Store::apply`]. Nothing touches the store until then.
///
/// # Examples
///
/// ```
/// use kvlite::{Batch, Store};
/// use kvlite::clock::ManualClock;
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
#[derive(Clone, Default)]
pub struct Batch {
    ops: Vec<Op>,
}

impl Batch {
    /// Creates an empty batch.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records storing `value` under `key` with no expiry, like [`Store::set`].
    pub fn put(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.ops.push(Op::Put(key.into(), value.into()));
    }

    /// Records removing `key`, like [`Store::delete`].
    ///
    /// When the batch is applied, `key` must have a live value at this point
    /// in the batch (either in the store or from an earlier
    /// [`put`](Self::put)), otherwise the whole batch is rejected.
    pub fn remove(&mut self, key: impl Into<String>) {
        self.ops.push(Op::Remove(key.into()));
    }

    /// Returns the number of recorded changes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// Returns `true` if no changes have been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }
}

impl fmt::Debug for Batch {
    // Values may be sensitive, so only the number of changes is shown.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Batch").field("ops", &self.ops.len()).finish_non_exhaustive()
    }
}

impl<C: Clock> Store<C> {
    /// Applies every change in `batch`, in order, or none of them.
    ///
    /// Changes see the effects of earlier changes in the same batch: putting a
    /// key and then removing it succeeds, while removing the same key twice
    /// fails. All expiry checks use a single reading of the clock, so a value
    /// cannot expire partway through a batch.
    ///
    /// # Errors
    ///
    /// Returns a [`BatchError`] if a removal targets a key with no live value
    /// at that point in the batch. The error names the key and its position;
    /// the store is left exactly as it was.
    ///
    /// # Examples
    ///
    /// ```
    /// use kvlite::{Batch, Store};
    /// use kvlite::clock::ManualClock;
    ///
    /// let mut store = Store::new(ManualClock::new());
    ///
    /// let mut batch = Batch::new();
    /// batch.put("a", b"1".to_vec());
    /// batch.remove("missing");
    ///
    /// let err = store.apply(batch).unwrap_err();
    /// assert_eq!(err.key(), "missing");
    /// assert_eq!(store.get("a"), None); // nothing was applied
    /// ```
    pub fn apply(&mut self, batch: Batch) -> Result<(), BatchError> {
        let now = self.clock.now_millis();
        self.validate(&batch, now)?;
        // Validation guarantees every removal hits a live entry, so applying
        // cannot fail and the batch takes effect in full.
        for op in batch.ops {
            match op {
                Op::Put(key, value) => {
                    self.entries.insert(key, Entry { value, expires_at: None });
                }
                Op::Remove(key) => {
                    self.entries.remove(&key);
                }
            }
        }
        Ok(())
    }

    /// Checks that `batch` would apply cleanly, without modifying the store.
    fn validate(&self, batch: &Batch, now: u64) -> Result<(), BatchError> {
        // Liveness of keys already touched by this batch, overriding the store.
        let mut overlay: HashMap<&str, bool> = HashMap::new();
        for (index, op) in batch.ops.iter().enumerate() {
            match op {
                Op::Put(key, _) => {
                    overlay.insert(key, true);
                }
                Op::Remove(key) => {
                    let live = overlay
                        .get(key.as_str())
                        .copied()
                        .unwrap_or_else(|| self.entries.get(key).is_some_and(|e| e.is_live(now)));
                    if !live {
                        return Err(BatchError::new(key.clone(), index));
                    }
                    overlay.insert(key, false);
                }
            }
        }
        Ok(())
    }
}

/// An error from [`Store::apply`]: a removal targeted a key with no live value.
///
/// When this is returned, none of the batch's changes were applied.
#[derive(Debug)]
pub struct BatchError {
    key: String,
    index: usize,
    backtrace: Backtrace,
}

impl BatchError {
    fn new(key: String, index: usize) -> Self {
        Self { key, index, backtrace: Backtrace::capture() }
    }

    /// Returns the key that could not be removed.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Returns the zero-based position of the failing change within the batch.
    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }
}

impl fmt::Display for BatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "batch rejected: change #{} removes key {:?}, which has no live value",
            self.index, self.key
        )?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for BatchError {}
