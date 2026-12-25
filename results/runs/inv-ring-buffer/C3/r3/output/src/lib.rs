//! A fixed-capacity ring buffer that keeps the most recent items.
//!
//! [`RingBuffer`] holds at most `capacity` values. Pushing into a full buffer
//! drops the oldest value to make room, so the buffer always contains the
//! most recently pushed items, e.g., the last 100 log lines. Values are
//! removed in FIFO order: [`RingBuffer::pop`] returns the oldest one.
//!
//! Storage for `capacity` items is allocated once in [`RingBuffer::new`];
//! `push` and `pop` never reallocate.
//!
//! # Examples
//!
//! ```
//! use ringbuf::RingBuffer;
//!
//! const MAX_LINES: usize = 2;
//!
//! let mut lines = RingBuffer::new(MAX_LINES);
//! lines.push("first");
//! lines.push("second");
//! lines.push("third"); // `"first"` is dropped
//!
//! assert_eq!(lines.pop(), Some("second"));
//! assert_eq!(lines.pop(), Some("third"));
//! assert_eq!(lines.pop(), None);
//! ```

use std::collections::VecDeque;

/// A fixed-capacity FIFO buffer that drops its oldest value when full.
///
/// See the [crate documentation](crate) for an overview.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RingBuffer<T> {
    // Invariant: `items.len() <= capacity` and `capacity > 0`.
    items: VecDeque<T>,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Creates an empty buffer that holds at most `capacity` values.
    ///
    /// # Examples
    ///
    /// ```
    /// use ringbuf::RingBuffer;
    ///
    /// let buffer: RingBuffer<u32> = RingBuffer::new(100);
    /// assert_eq!(buffer.capacity(), 100);
    /// assert!(buffer.is_empty());
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is 0. A zero-capacity buffer could never hold a
    /// value, so passing 0 is treated as a programming error.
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
    /// let mut buffer = RingBuffer::new(2);
    /// buffer.push(1);
    /// buffer.push(2);
    /// buffer.push(3);
    ///
    /// assert_eq!(buffer.len(), 2);
    /// assert_eq!(buffer.pop(), Some(2));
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
    /// let mut buffer = RingBuffer::new(4);
    /// buffer.push('a');
    /// buffer.push('b');
    ///
    /// assert_eq!(buffer.pop(), Some('a'));
    /// assert_eq!(buffer.pop(), Some('b'));
    /// assert_eq!(buffer.pop(), None);
    /// ```
    pub fn pop(&mut self) -> Option<T> {
        self.items.pop_front()
    }

    /// Returns the number of values currently in the buffer.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` if the buffer contains no values.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns the maximum number of values the buffer can hold.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }
}
