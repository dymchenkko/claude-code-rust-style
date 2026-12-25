//! A fixed-capacity ring buffer.
//!
//! [`RingBuffer`] keeps the most recent `N` items pushed into it. Once it is
//! full, every [`push`](RingBuffer::push) evicts the oldest item, so memory use
//! stays bounded no matter how many items are pushed. A typical use is retaining
//! the last few hundred log lines for diagnostics.
//!
//! Items are removed in first-in, first-out order via [`pop`](RingBuffer::pop).
//!
//! # Examples
//!
//! ```
//! use ringbuf::RingBuffer;
//!
//! const RECENT_LINES: usize = 3;
//!
//! let mut lines = RingBuffer::new(RECENT_LINES);
//! for line in ["a", "b", "c", "d"] {
//!     lines.push(line);
//! }
//!
//! // "a" was evicted to make room for "d".
//! assert_eq!(lines.pop(), Some("b"));
//! assert_eq!(lines.pop(), Some("c"));
//! assert_eq!(lines.pop(), Some("d"));
//! assert_eq!(lines.pop(), None);
//! ```

use std::collections::VecDeque;

/// A bounded FIFO buffer that drops its oldest item when full.
///
/// The capacity is fixed at construction. Storage for all `capacity` items is
/// allocated up front, so [`push`](Self::push) never reallocates.
///
/// # Examples
///
/// ```
/// use ringbuf::RingBuffer;
///
/// let mut buf = RingBuffer::new(2);
/// buf.push(1);
/// buf.push(2);
/// buf.push(3); // evicts 1
///
/// assert_eq!(buf.len(), 2);
/// assert_eq!(buf.pop(), Some(2));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RingBuffer<T> {
    items: VecDeque<T>,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Creates an empty buffer that holds at most `capacity` items.
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is 0. A zero-capacity buffer could never hold an
    /// item, so passing 0 is treated as a programming error.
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
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "RingBuffer capacity must be greater than 0");
        Self {
            items: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Appends `value`, dropping the oldest item first if the buffer is full.
    ///
    /// # Examples
    ///
    /// ```
    /// use ringbuf::RingBuffer;
    ///
    /// let mut buf = RingBuffer::new(1);
    /// buf.push('x');
    /// buf.push('y'); // 'x' is dropped
    /// assert_eq!(buf.pop(), Some('y'));
    /// ```
    pub fn push(&mut self, value: T) {
        if self.items.len() == self.capacity {
            self.items.pop_front();
        }
        self.items.push_back(value);
    }

    /// Removes and returns the oldest item, or `None` if the buffer is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use ringbuf::RingBuffer;
    ///
    /// let mut buf = RingBuffer::new(4);
    /// buf.push(1);
    /// buf.push(2);
    /// assert_eq!(buf.pop(), Some(1));
    /// assert_eq!(buf.pop(), Some(2));
    /// assert_eq!(buf.pop(), None);
    /// ```
    pub fn pop(&mut self) -> Option<T> {
        self.items.pop_front()
    }

    /// Returns the number of items currently stored.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` if the buffer holds no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns the maximum number of items the buffer can hold.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }
}
