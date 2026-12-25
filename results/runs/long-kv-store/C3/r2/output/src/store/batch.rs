//! Atomic batches of changes: [`Batch`], [`Store::apply`] and [`BatchError`].

use std::backtrace::{Backtrace, BacktraceStatus};
use std::collections::HashMap;
use std::fmt;

use super::Store;
use crate::clock::Clock;

/// A list of changes that [`Store::apply`] applies together, or not at all.
///
/// Changes are recorded in order and nothing touches a store until the batch
/// is applied. A `put` behaves like [`Store::set`]: the value never expires
/// and replaces any previous value and expiry. A `remove` requires the key to
/// hold a live value at that point in the batch, either in the store or from
/// an earlier `put` in the same batch.
///
/// # Examples
///
/// ```
/// use kvlite::{Batch, Store};
/// use kvlite::clock::ManualClock;
///
/// let mut store = Store::new(ManualClock::new());
/// store.set("draft", b"wip".to_vec());
///
/// let mut batch = Batch::new();
/// batch.put("published", b"final".to_vec());
/// batch.remove("draft");
/// store.apply(batch)?;
///
/// assert_eq!(store.get("published"), Some(b"final".to_vec()));
/// assert_eq!(store.get("draft"), None);
/// # Ok::<(), kvlite::BatchError>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    ops: Vec<Op>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Put(String, Vec<u8>),
    Remove(String),
}

impl Op {
    fn key(&self) -> &str {
        match self {
            Self::Put(key, _) | Self::Remove(key) => key,
        }
    }
}

impl Batch {
    /// Creates an empty batch.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records storing `value` under `key` with no expiry.
    pub fn put(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.ops.push(Op::Put(key.into(), value.into()));
    }

    /// Records removing `key`, which must hold a live value when applied.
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

impl<C: Clock> Store<C> {
    /// Applies every change in `batch` in order, or none of them.
    ///
    /// The whole batch is checked against a single reading of the clock
    /// before anything is changed, so no key can expire part-way through.
    /// An empty batch always succeeds.
    ///
    /// # Errors
    ///
    /// Returns a [`BatchError`] if a `remove` names a key with no live value
    /// at that point in the batch: missing, expired, or already removed by an
    /// earlier change in the batch. The store is left unchanged. The error
    /// reports the offending [key](BatchError::key) and
    /// [position](BatchError::index), and hands the batch back through
    /// [`BatchError::into_batch`].
    pub fn apply(&mut self, batch: Batch) -> Result<(), BatchError> {
        let now = self.clock.now_millis();
        if let Some(index) = self.first_invalid_remove(&batch, now) {
            return Err(BatchError::new(batch, index));
        }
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

    /// Returns the index of the first `remove` in `batch` whose key would not
    /// be live when reached, without modifying the store.
    fn first_invalid_remove(&self, batch: &Batch, now: u64) -> Option<usize> {
        // Liveness of keys already touched by the batch, overriding the store.
        let mut touched: HashMap<&str, bool> = HashMap::new();
        for (index, op) in batch.ops.iter().enumerate() {
            let key = op.key();
            match op {
                Op::Put(..) => {
                    touched.insert(key, true);
                }
                Op::Remove(_) => {
                    let live = touched
                        .get(key)
                        .copied()
                        .unwrap_or_else(|| self.entries.get(key).is_some_and(|e| e.is_live(now)));
                    if !live {
                        return Some(index);
                    }
                    touched.insert(key, false);
                }
            }
        }
        None
    }
}

/// A [`Batch`] was rejected because it removes a key with no live value.
///
/// The store the batch was applied to is unchanged.
pub struct BatchError {
    batch: Batch,
    index: usize,
    backtrace: Backtrace,
}

impl BatchError {
    fn new(batch: Batch, index: usize) -> Self {
        Self {
            batch,
            index,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the key the failing `remove` named.
    pub fn key(&self) -> &str {
        self.batch.ops[self.index].key()
    }

    /// Returns the zero-based position of the failing change within the batch.
    pub fn index(&self) -> usize {
        self.index
    }

    /// Returns the rejected batch, so it can be inspected, fixed or retried.
    pub fn into_batch(self) -> Batch {
        self.batch
    }
}

// Hand-written so that formatting an error does not dump every value in the batch.
impl fmt::Debug for BatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BatchError")
            .field("key", &self.key())
            .field("index", &self.index)
            .field("batch_len", &self.batch.len())
            .field("backtrace", &self.backtrace)
            .finish()
    }
}

impl fmt::Display for BatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "batch rejected: change {} removes key {:?}, which has no live value",
            self.index,
            self.key()
        )?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for BatchError {}
