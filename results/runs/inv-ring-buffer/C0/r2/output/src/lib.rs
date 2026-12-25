//! A fixed-capacity ring buffer.
//!
//! [`RingBuffer`] keeps the most recent `capacity` items pushed into it. When it
//! is full, pushing a new item drops the oldest one.
//!
//! ```
//! use ringbuf::RingBuffer;
//!
//! let mut lines = RingBuffer::new(2);
//! lines.push("a");
//! lines.push("b");
//! lines.push("c"); // drops "a"
//! assert_eq!(lines.pop(), Some("b"));
//! assert_eq!(lines.pop(), Some("c"));
//! assert_eq!(lines.pop(), None);
//! ```

use std::collections::VecDeque;

/// A FIFO buffer with a fixed capacity that keeps the most recent items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RingBuffer<T> {
    items: VecDeque<T>,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Creates an empty buffer that holds at most `capacity` items.
    ///
    /// Storage for all `capacity` items is allocated up front.
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is 0. A zero-capacity ring buffer can never hold
    /// anything, so this is treated as a programming error rather than a
    /// recoverable condition.
    #[track_caller]
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "RingBuffer capacity must be greater than 0");
        Self {
            items: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Appends `value` as the newest item.
    ///
    /// If the buffer is full, the oldest item is dropped to make room.
    pub fn push(&mut self, value: T) {
        if self.items.len() == self.capacity {
            self.items.pop_front();
        }
        self.items.push_back(value);
    }

    /// Removes and returns the oldest item, or `None` if the buffer is empty.
    pub fn pop(&mut self) -> Option<T> {
        self.items.pop_front()
    }

    /// Returns the number of items currently in the buffer.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` if the buffer contains no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns the maximum number of items the buffer can hold.
    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn new_is_empty() {
        let buf: RingBuffer<i32> = RingBuffer::new(3);
        assert_eq!(buf.len(), 0);
        assert!(buf.is_empty());
        assert_eq!(buf.capacity(), 3);
    }

    #[test]
    #[should_panic(expected = "capacity must be greater than 0")]
    fn zero_capacity_panics() {
        let _ = RingBuffer::<i32>::new(0);
    }

    #[test]
    fn pop_empty_returns_none() {
        let mut buf: RingBuffer<i32> = RingBuffer::new(1);
        assert_eq!(buf.pop(), None);
    }

    #[test]
    fn fifo_order_below_capacity() {
        let mut buf = RingBuffer::new(5);
        buf.push(1);
        buf.push(2);
        buf.push(3);
        assert_eq!(buf.len(), 3);
        assert!(!buf.is_empty());
        assert_eq!(buf.pop(), Some(1));
        assert_eq!(buf.pop(), Some(2));
        assert_eq!(buf.pop(), Some(3));
        assert_eq!(buf.pop(), None);
        assert!(buf.is_empty());
    }

    #[test]
    fn overwrites_oldest_when_full() {
        let mut buf = RingBuffer::new(3);
        for i in 1..=5 {
            buf.push(i);
        }
        assert_eq!(buf.len(), 3);
        assert_eq!(buf.capacity(), 3);
        assert_eq!(buf.pop(), Some(3));
        assert_eq!(buf.pop(), Some(4));
        assert_eq!(buf.pop(), Some(5));
        assert_eq!(buf.pop(), None);
    }

    #[test]
    fn capacity_one_keeps_latest() {
        let mut buf = RingBuffer::new(1);
        buf.push("a");
        buf.push("b");
        assert_eq!(buf.len(), 1);
        assert_eq!(buf.pop(), Some("b"));
        assert_eq!(buf.pop(), None);
    }

    #[test]
    fn interleaved_push_pop_wraps_correctly() {
        let mut buf = RingBuffer::new(3);
        let mut expected = std::collections::VecDeque::new();
        for i in 0..100 {
            buf.push(i);
            expected.push_back(i);
            if expected.len() > 3 {
                expected.pop_front();
            }
            if i % 3 == 0 {
                assert_eq!(buf.pop(), expected.pop_front());
            }
            assert_eq!(buf.len(), expected.len());
        }
        while let Some(v) = buf.pop() {
            assert_eq!(Some(v), expected.pop_front());
        }
        assert!(expected.is_empty());
    }

    #[test]
    fn evicted_and_remaining_values_are_dropped() {
        let tracker = Rc::new(());
        {
            let mut buf = RingBuffer::new(2);
            for _ in 0..5 {
                buf.push(Rc::clone(&tracker));
            }
            // Only the 2 retained clones plus the original remain alive.
            assert_eq!(Rc::strong_count(&tracker), 3);
        }
        assert_eq!(Rc::strong_count(&tracker), 1);
    }

    #[test]
    fn works_with_non_clone_types() {
        struct NotClone(u32);
        let mut buf = RingBuffer::new(2);
        buf.push(NotClone(1));
        buf.push(NotClone(2));
        buf.push(NotClone(3));
        assert_eq!(buf.pop().map(|v| v.0), Some(2));
    }
}
