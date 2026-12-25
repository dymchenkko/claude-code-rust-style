//! A fixed-capacity ring buffer.
//!
//! [`RingBuffer`] keeps the most recent `capacity` values pushed into it. Once
//! it is full, each new value evicts the oldest one.
//!
//! ```
//! use ringbuf::RingBuffer;
//!
//! const MAX_LOG_LINES: usize = 3;
//!
//! let mut lines = RingBuffer::new(MAX_LOG_LINES);
//! for line in ["a", "b", "c", "d"] {
//!     lines.push(line);
//! }
//! assert_eq!(lines.len(), 3);
//! assert_eq!(lines.pop(), Some("b"));
//! ```

use std::collections::VecDeque;

/// A FIFO buffer holding at most `capacity` values, dropping the oldest value
/// when a new one is pushed into a full buffer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RingBuffer<T> {
    items: VecDeque<T>,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Creates an empty buffer that holds at most `capacity` values.
    ///
    /// Storage for all `capacity` values is allocated up front.
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is 0. A zero-capacity ring buffer cannot hold any
    /// value, so this always indicates a programming error in the caller.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "RingBuffer capacity must be greater than 0");
        Self {
            items: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Appends `value` as the newest element.
    ///
    /// If the buffer is full, the oldest value is dropped first to make room.
    pub fn push(&mut self, value: T) {
        if self.items.len() == self.capacity {
            self.items.pop_front();
        }
        self.items.push_back(value);
    }

    /// Removes and returns the oldest value, or `None` if the buffer is empty.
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

    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn new_buffer_is_empty() {
        let buffer: RingBuffer<i32> = RingBuffer::new(4);
        assert!(buffer.is_empty());
        assert_eq!(buffer.len(), 0);
        assert_eq!(buffer.capacity(), 4);
    }

    #[test]
    #[should_panic(expected = "capacity must be greater than 0")]
    fn new_panics_on_zero_capacity() {
        let _ = RingBuffer::<i32>::new(0);
    }

    #[test]
    fn pop_on_empty_returns_none() {
        let mut buffer: RingBuffer<i32> = RingBuffer::new(2);
        assert_eq!(buffer.pop(), None);
    }

    #[test]
    fn pop_returns_values_oldest_first() {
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
    fn capacity_one_keeps_only_latest() {
        let mut buffer = RingBuffer::new(1);
        buffer.push("a");
        buffer.push("b");
        assert_eq!(buffer.len(), 1);
        assert_eq!(buffer.pop(), Some("b"));
        assert!(buffer.is_empty());
    }

    #[test]
    fn interleaved_push_and_pop_wraps_around() {
        let mut buffer = RingBuffer::new(2);
        buffer.push(1);
        buffer.push(2);
        assert_eq!(buffer.pop(), Some(1));
        buffer.push(3);
        buffer.push(4); // Evicts 2.
        assert_eq!(buffer.pop(), Some(3));
        buffer.push(5);
        assert_eq!(buffer.pop(), Some(4));
        assert_eq!(buffer.pop(), Some(5));
        assert_eq!(buffer.pop(), None);
    }

    #[test]
    fn evicted_values_are_dropped() {
        struct DropCounter(Rc<Cell<usize>>);
        impl Drop for DropCounter {
            fn drop(&mut self) {
                self.0.set(self.0.get() + 1);
            }
        }

        let drops = Rc::new(Cell::new(0));
        let mut buffer = RingBuffer::new(2);
        for _ in 0..5 {
            buffer.push(DropCounter(Rc::clone(&drops)));
        }
        assert_eq!(drops.get(), 3);
        drop(buffer);
        assert_eq!(drops.get(), 5);
    }
}
