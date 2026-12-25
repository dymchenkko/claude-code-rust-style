//! Groups of changes that are applied to a store all at once.

use std::error::Error;
use std::fmt;

/// A single change recorded in a [`Batch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Op {
    Put { key: String, value: Vec<u8> },
    Remove { key: String },
}

/// An ordered list of changes for [`Store::apply`](crate::Store::apply) to
/// make all together, or not at all.
///
/// Building a batch does not touch any store; checks happen when it is
/// applied.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    ops: Vec<Op>,
}

impl Batch {
    /// Creates an empty batch.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records storing `value` under `key` with no expiry, as
    /// [`Store::set`](crate::Store::set) does.
    pub fn put(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.ops.push(Op::Put {
            key: key.into(),
            value: value.into(),
        });
    }

    /// Records removing `key`.
    ///
    /// When the batch is applied, `key` must have a live value at this point
    /// in the batch, either already in the store or from an earlier
    /// [`put`](Self::put) in this batch; otherwise the whole batch fails.
    pub fn remove(&mut self, key: impl Into<String>) {
        self.ops.push(Op::Remove { key: key.into() });
    }

    /// Returns the number of changes recorded.
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// Returns `true` if no changes have been recorded.
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    pub(crate) fn ops(&self) -> &[Op] {
        &self.ops
    }

    pub(crate) fn into_ops(self) -> Vec<Op> {
        self.ops
    }
}

/// An error returned by [`Store::apply`](crate::Store::apply). When it is
/// returned, the store has not been changed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ApplyError {
    /// The batch removes a key that has no live value at that point.
    MissingKey {
        /// The key that could not be removed.
        key: String,
        /// The position of the failing change in the batch, starting at 0.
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

impl Error for ApplyError {}
