//! A fixed-capacity ring buffer that keeps the most recent items.
//!
//! [`RingBuffer`] holds at most `capacity` values. Pushing into a full buffer
//! drops the oldest value, which makes it a good fit for "keep the last N"
//! use cases such as recent log lines or samples.
//!
//! # Examples
//!
//! ```
//! use ringbuf::RingBuffer;
//!
//! let mut lines = RingBuffer::new(2);
//! lines.push("first");
//! lines.push("second");
//! lines.push("third"); // "first" is dropped
//!
//! assert_eq!(lines.pop(), Some("second"));
//! assert_eq!(lines.pop(), Some("third"));
//! assert_eq!(lines.pop(), None);
//! ```

use std::collections::VecDeque;

/// A fixed-capacity FIFO buffer that overwrites its oldest value when full.
///
/// Values are removed in the order they were pushed (oldest first). The
/// buffer never grows beyond the capacity given to [`RingBuffer::new`], and
/// all storage is allocated up front.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RingBuffer<T> {
    items: VecDeque<T>,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Creates an empty buffer that holds at most `capacity` values.
    ///
    /// Storage for `capacity` values is allocated immediately.
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is 0. A zero-capacity ring buffer can never hold
    /// a value, so requesting one is treated as a programming error.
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
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "RingBuffer capacity must be greater than 0");
        Self {
            items: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Appends a value, dropping the oldest value if the buffer is full.
    ///
    /// # Examples
    ///
    /// ```
    /// use ringbuf::RingBuffer;
    ///
    /// let mut buffer = RingBuffer::new(1);
    /// buffer.push(1);
    /// buffer.push(2);
    /// assert_eq!(buffer.len(), 1);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_buffer_is_empty() {
        let buffer: RingBuffer<i32> = RingBuffer::new(3);
        assert_eq!(buffer.len(), 0);
        assert!(buffer.is_empty());
        assert_eq!(buffer.capacity(), 3);
    }

    #[test]
    #[should_panic(expected = "capacity must be greater than 0")]
    fn zero_capacity_panics() {
        let _ = RingBuffer::<i32>::new(0);
    }

    #[test]
    fn pop_on_empty_returns_none() {
        let mut buffer: RingBuffer<i32> = RingBuffer::new(2);
        assert_eq!(buffer.pop(), None);
    }

    #[test]
    fn push_and_pop_are_fifo() {
        let mut buffer = RingBuffer::new(3);
        buffer.push(1);
        buffer.push(2);
        buffer.push(3);
        assert_eq!(buffer.len(), 3);
        assert_eq!(buffer.pop(), Some(1));
        assert_eq!(buffer.pop(), Some(2));
        assert_eq!(buffer.pop(), Some(3));
        assert_eq!(buffer.pop(), None);
        assert!(buffer.is_empty());
    }

    #[test]
    fn push_when_full_drops_oldest() {
        let mut buffer = RingBuffer::new(3);
        for i in 1..=5 {
            buffer.push(i);
        }
        assert_eq!(buffer.len(), 3);
        assert_eq!(buffer.capacity(), 3);
        assert_eq!(buffer.pop(), Some(3));
        assert_eq!(buffer.pop(), Some(4));
        assert_eq!(buffer.pop(), Some(5));
        assert_eq!(buffer.pop(), None);
    }

    #[test]
    fn capacity_one_keeps_latest() {
        let mut buffer = RingBuffer::new(1);
        buffer.push("a");
        buffer.push("b");
        assert_eq!(buffer.len(), 1);
        assert_eq!(buffer.pop(), Some("b"));
        assert!(buffer.is_empty());
    }

    #[test]
    fn interleaved_push_and_pop_wraps_correctly() {
        let mut buffer = RingBuffer::new(2);
        buffer.push(1);
        buffer.push(2);
        assert_eq!(buffer.pop(), Some(1));
        buffer.push(3);
        buffer.push(4); // full: drops 2
        assert_eq!(buffer.pop(), Some(3));
        assert_eq!(buffer.pop(), Some(4));
        buffer.push(5);
        assert_eq!(buffer.len(), 1);
        assert_eq!(buffer.pop(), Some(5));
    }

    #[test]
    fn dropped_values_are_released() {
        use std::rc::Rc;

        let tracked = Rc::new(());
        let mut buffer = RingBuffer::new(2);
        buffer.push(Rc::clone(&tracked));
        buffer.push(Rc::clone(&tracked));
        assert_eq!(Rc::strong_count(&tracked), 3);
        buffer.push(Rc::clone(&tracked)); // evicts one clone
        assert_eq!(Rc::strong_count(&tracked), 3);
        drop(buffer);
        assert_eq!(Rc::strong_count(&tracked), 1);
    }

    #[test]
    fn storage_does_not_grow_past_capacity() {
        let mut buffer = RingBuffer::new(4);
        for i in 0..1000 {
            buffer.push(i);
            assert!(buffer.len() <= buffer.capacity());
        }
        assert_eq!(buffer.len(), 4);
    }

    #[test]
    fn is_send_and_sync_when_t_is() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<RingBuffer<String>>();
    }
}
