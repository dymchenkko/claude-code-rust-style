//! Groups of changes applied all-or-nothing by [`Store::apply`](crate::Store::apply).

use std::fmt;

/// One change in a [`Batch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Op {
    Put { key: String, value: Vec<u8> },
    Remove { key: String },
}

/// An ordered list of changes to apply atomically with
/// [`Store::apply`](crate::Store::apply).
///
/// Building a batch never touches a store; nothing is checked until it is
/// applied.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    pub(crate) ops: Vec<Op>,
}

impl Batch {
    /// Creates an empty batch.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a write of `value` to `key`. Like [`Store::set`](crate::Store::set),
    /// the value never expires and replaces any previous value and expiry.
    pub fn put(&mut self, key: impl Into<String>, value: Vec<u8>) -> &mut Self {
        self.ops.push(Op::Put { key: key.into(), value });
        self
    }

    /// Adds a removal of `key`. When applied, `key` must have a live value at
    /// that point in the batch (in the store, or from an earlier `put` in
    /// this batch), otherwise the whole batch fails.
    pub fn remove(&mut self, key: impl Into<String>) -> &mut Self {
        self.ops.push(Op::Remove { key: key.into() });
        self
    }

    /// Number of changes in the batch.
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// Whether the batch has no changes.
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }
}

/// Why [`Store::apply`](crate::Store::apply) rejected a batch. When this is
/// returned, the store was not modified.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum BatchError {
    /// A `remove` targeted a key with no live value at that point in the batch.
    RemoveMissing {
        /// The key that had no live value.
        key: String,
        /// Position of the failing operation in the batch (0-based).
        index: usize,
    },
}

impl BatchError {
    /// The key that caused the batch to fail.
    pub fn key(&self) -> &str {
        match self {
            Self::RemoveMissing { key, .. } => key,
        }
    }
}

impl fmt::Display for BatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RemoveMissing { key, index } => {
                write!(f, "batch operation {index}: cannot remove {key:?}: no live value")
            }
        }
    }
}

impl std::error::Error for BatchError {}
