//! Groups of changes applied to a store all at once.

/// One change recorded in a [`Batch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Op {
    Put { key: String, value: Vec<u8> },
    Remove { key: String },
}

/// An ordered list of changes that [`Store::apply`](crate::Store::apply) applies atomically.
///
/// Recording changes in a batch has no effect on any store. The changes take effect
/// only when the batch is applied, and then either all of them do or none do.
///
/// # Examples
///
/// ```
/// use kvlite::{Batch, Store};
/// use kvlite::clock::SystemClock;
///
/// let mut store = Store::new(SystemClock);
/// store.set("pending:42", b"order");
///
/// let mut batch = Batch::new();
/// batch.remove("pending:42");
/// batch.put("done:42", b"order".to_vec());
/// store.apply(batch).unwrap();
///
/// assert_eq!(store.get("pending:42"), None);
/// assert_eq!(store.get("done:42"), Some(b"order".to_vec()));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    ops: Vec<Op>,
}

impl Batch {
    /// Creates an empty batch.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records storing `value` under `key` with no expiry.
    ///
    /// When applied, this behaves like [`Store::set`](crate::Store::set): it replaces any
    /// previous value and clears any previous expiry.
    pub fn put(&mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.ops.push(Op::Put {
            key: key.into(),
            value: value.into(),
        });
    }

    /// Records removing `key`.
    ///
    /// When applied, `key` must have a live value at this point in the batch: either in
    /// the store, or put by an earlier change in the same batch and not removed since.
    /// Otherwise the whole batch fails.
    pub fn remove(&mut self, key: impl Into<String>) {
        self.ops.push(Op::Remove { key: key.into() });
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

    pub(crate) fn ops(&self) -> &[Op] {
        &self.ops
    }

    pub(crate) fn into_ops(self) -> Vec<Op> {
        self.ops
    }
}
