//! A fixed-capacity ring buffer that keeps the most recent items.
//!
//! [`RingBuffer`] holds at most `capacity` values. Pushing into a full buffer
//! drops the oldest value to make room, so the buffer always contains the
//! newest `capacity` items pushed. Values are popped in FIFO order, oldest
//! first.
//!
//! This is useful for bounded histories such as "the last 100 log lines",
//! where memory use must stay constant regardless of how many items arrive.
//!
//! Storage for `capacity` items is allocated once, up front, in
//! [`RingBuffer::new`]; `push` and `pop` never reallocate.
//!
//! # Examples
//!
//! ```
//! use ringbuf::RingBuffer;
//!
//! /// How many log lines we keep for crash reports.
//! const LOG_HISTORY: usize = 3;
//!
//! let mut log = RingBuffer::new(LOG_HISTORY);
//! for line in ["boot", "connect", "send", "recv"] {
//!     log.push(line);
//! }
//!
//! // "boot" was dropped to make room for "recv".
//! assert_eq!(log.len(), 3);
//! assert_eq!(log.pop(), Some("connect"));
//! assert_eq!(log.pop(), Some("send"));
//! assert_eq!(log.pop(), Some("recv"));
//! assert_eq!(log.pop(), None);
//! ```

use std::collections::VecDeque;

/// A fixed-capacity FIFO buffer that overwrites its oldest value when full.
///
/// See the [crate-level documentation](crate) for an overview.
///
/// # Examples
///
/// ```
/// use ringbuf::RingBuffer;
///
/// let mut buf = RingBuffer::new(2);
/// buf.push(1);
/// buf.push(2);
/// buf.push(3); // drops 1
///
/// assert_eq!(buf.pop(), Some(2));
/// assert_eq!(buf.pop(), Some(3));
/// assert!(buf.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RingBuffer<T> {
    // Invariant: `items.len() <= capacity` and `capacity > 0`.
    items: VecDeque<T>,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Creates an empty buffer that holds at most `capacity` values.
    ///
    /// Storage for all `capacity` values is allocated immediately.
    ///
    /// # Examples
    ///
    /// ```
    /// use ringbuf::RingBuffer;
    ///
    /// let buf: RingBuffer<String> = RingBuffer::new(100);
    /// assert_eq!(buf.capacity(), 100);
    /// assert!(buf.is_empty());
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is 0. A zero-capacity ring buffer could never hold
    /// a value, so requesting one is treated as a programming error.
    ///
    /// Also panics if allocating storage for `capacity` values fails (for
    /// example, if the requested size exceeds `isize::MAX` bytes).
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "RingBuffer capacity must be greater than 0");
        Self {
            items: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Appends `value`, dropping the oldest value first if the buffer is full.
    ///
    /// # Examples
    ///
    /// ```
    /// use ringbuf::RingBuffer;
    ///
    /// let mut buf = RingBuffer::new(1);
    /// buf.push('a');
    /// buf.push('b'); // 'a' is dropped
    /// assert_eq!(buf.pop(), Some('b'));
    /// ```
    pub fn push(&mut self, value: T) {
        if self.items.len() == self.capacity {
            self.items.pop_front();
        }
        self.items.push_back(value);
    }

    /// Removes and returns the oldest value, or `None` if the buffer is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use ringbuf::RingBuffer;
    ///
    /// let mut buf = RingBuffer::new(4);
    /// assert_eq!(buf.pop(), None);
    /// buf.push(7);
    /// assert_eq!(buf.pop(), Some(7));
    /// ```
    pub fn pop(&mut self) -> Option<T> {
        self.items.pop_front()
    }

    /// Returns the number of values currently stored.
    ///
    /// This never exceeds [`capacity`](Self::capacity).
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` if the buffer holds no values.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns the maximum number of values the buffer can hold.
    ///
    /// This is the value passed to [`new`](Self::new) and never changes.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }
}
