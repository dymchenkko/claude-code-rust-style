//! Groups of changes that are applied to a store all together or not at all.

use std::fmt;

/// A single change recorded in a [`Batch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Op {
    Put { key: String, value: Vec<u8> },
    Remove { key: String },
}

/// An ordered list of changes to apply atomically with
/// [`Store::apply`](crate::Store::apply).
///
/// Building a batch does not touch any store, so nothing is checked until the
/// batch is applied.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    pub(crate) ops: Vec<Op>,
}

impl Batch {
    /// Creates an empty batch.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records storing `value` under `key` with no expiry, as
    /// [`Store::set`](crate::Store::set) does.
    pub fn put(&mut self, key: impl Into<String>, value: Vec<u8>) {
        self.ops.push(Op::Put {
            key: key.into(),
            value,
        });
    }

    /// Records removing `key`. When the batch is applied, `key` must have a
    /// live value at this point in the batch, or the whole batch fails.
    pub fn remove(&mut self, key: impl Into<String>) {
        self.ops.push(Op::Remove { key: key.into() });
    }
}

/// The reason [`Store::apply`](crate::Store::apply) rejected a batch. The
/// store is unchanged when this is returned.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ApplyError {
    /// A remove targeted a key with no live value at that point in the
    /// batch: the key was missing or expired in the store, or an earlier
    /// change in the same batch removed it.
    KeyNotFound {
        /// The key that could not be removed.
        key: String,
        /// The zero-based position of the failing change in the batch.
        index: usize,
    },
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyNotFound { key, index } => {
                write!(
                    f,
                    "batch change {index} removes key {key:?}, which has no live value"
                )
            }
        }
    }
}

impl std::error::Error for ApplyError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_changes_in_order() {
        let mut batch = Batch::new();
        batch.put("a", vec![1]);
        batch.remove(String::from("b"));
        batch.put("a", vec![2]);
        assert_eq!(
            batch.ops,
            vec![
                Op::Put {
                    key: "a".to_string(),
                    value: vec![1]
                },
                Op::Remove {
                    key: "b".to_string()
                },
                Op::Put {
                    key: "a".to_string(),
                    value: vec![2]
                },
            ]
        );
    }

    #[test]
    fn new_batch_is_empty() {
        assert!(Batch::new().ops.is_empty());
        assert_eq!(Batch::new(), Batch::default());
    }

    #[test]
    fn error_message_names_key_and_position() {
        let err = ApplyError::KeyNotFound {
            key: "k\n".to_string(),
            index: 3,
        };
        assert_eq!(
            err.to_string(),
            r#"batch change 3 removes key "k\n", which has no live value"#
        );
    }
}
