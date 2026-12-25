//! Atomic groups of changes: [`Batch`] and [`ApplyError`].

use std::backtrace::Backtrace;
use std::fmt;

/// One change in a [`Batch`].
#[derive(Clone)]
pub(crate) enum Op {
    Put(String, Vec<u8>),
    Remove(String),
}

/// A list of changes that [`Store::apply`](crate::Store::apply) applies
/// together: either all of them take effect, in order, or none do.
///
/// Building a batch does not touch any store; the changes are only checked
/// and applied by [`Store::apply`](crate::Store::apply).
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
#[derive(Clone, Default)]
pub struct Batch {
    pub(crate) ops: Vec<Op>,
}

impl Batch {
    /// Creates an empty batch.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a change that stores `value` under `key` with no expiry, like
    /// [`Store::set`](crate::Store::set).
    pub fn put(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.ops.push(Op::Put(key.into(), value.into()));
    }

    /// Adds a change that removes `key`.
    ///
    /// When the batch is applied, `key` must have a live value at this point
    /// in the batch — either in the store or from an earlier
    /// [`put`](Self::put) in the same batch — or the whole batch fails.
    pub fn remove(&mut self, key: impl Into<String>) {
        self.ops.push(Op::Remove(key.into()));
    }

    /// Returns the number of changes in the batch.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// Returns `true` if the batch has no changes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }
}

// Manual impl so values (which may be sensitive) are never written to logs.
impl fmt::Debug for Batch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Batch").field("changes", &self.ops.len()).finish_non_exhaustive()
    }
}

/// Why [`Store::apply`](crate::Store::apply) rejected a batch.
///
/// When this is returned the store has not been changed at all.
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
/// assert_eq!(err.index(), 1);
/// assert!(store.is_empty()); // the put was not applied either
/// ```
#[derive(Debug)]
pub struct ApplyError {
    key: String,
    index: usize,
    backtrace: Backtrace,
}

impl ApplyError {
    pub(crate) fn missing_key(key: String, index: usize) -> Self {
        Self { key, index, backtrace: Backtrace::capture() }
    }

    /// Returns the key of the remove that failed because the key had no live
    /// value.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Returns the zero-based position of the failing change in the batch.
    ///
    /// Useful when the same key appears more than once.
    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// It is only populated if backtraces are enabled, for example with
    /// `RUST_BACKTRACE=1`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "batch rejected: change {} removes key {:?}, which has no live value",
            self.index, self.key
        )
    }
}

impl std::error::Error for ApplyError {}
