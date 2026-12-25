//! A fixed-capacity ring buffer.
//!
//! [`RingBuffer`] keeps the most recent `capacity` items pushed into it. When the
//! buffer is full, pushing a new item evicts the oldest one.
//!
//! ```
//! use ringbuf::RingBuffer;
//!
//! let mut lines = RingBuffer::new(2);
//! lines.push("a");
//! lines.push("b");
//! lines.push("c"); // evicts "a"
//!
//! assert_eq!(lines.pop(), Some("b"));
//! assert_eq!(lines.pop(), Some("c"));
//! assert_eq!(lines.pop(), None);
//! ```

#![warn(missing_docs)]

use std::collections::VecDeque;

/// A FIFO buffer with a fixed capacity that drops its oldest item when full.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RingBuffer<T> {
    items: VecDeque<T>,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Creates an empty buffer that holds at most `capacity` items.
    ///
    /// Storage for `capacity` items is allocated up front, so pushes never reallocate.
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is 0. A zero-capacity ring buffer cannot hold anything,
    /// so this always indicates a bug in the caller.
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
    /// If the buffer is already full, the oldest item is dropped to make room.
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
    fn new_buffer_is_empty() {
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
        let mut buf: RingBuffer<i32> = RingBuffer::new(2);
        assert_eq!(buf.pop(), None);
    }

    #[test]
    fn fifo_order_below_capacity() {
        let mut buf = RingBuffer::new(4);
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
    fn push_when_full_drops_oldest() {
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
    fn capacity_one_keeps_only_latest() {
        let mut buf = RingBuffer::new(1);
        buf.push("a");
        buf.push("b");
        assert_eq!(buf.len(), 1);
        assert_eq!(buf.pop(), Some("b"));
        assert_eq!(buf.pop(), None);
    }

    #[test]
    fn interleaved_push_and_pop_wraps_around() {
        let mut buf = RingBuffer::new(3);
        buf.push(1);
        buf.push(2);
        assert_eq!(buf.pop(), Some(1));
        buf.push(3);
        buf.push(4);
        buf.push(5); // full: drops 2
        assert_eq!(buf.len(), 3);
        assert_eq!(buf.pop(), Some(3));
        buf.push(6);
        assert_eq!(buf.pop(), Some(4));
        assert_eq!(buf.pop(), Some(5));
        assert_eq!(buf.pop(), Some(6));
        assert!(buf.is_empty());
    }

    #[test]
    fn keeps_last_n_of_many() {
        let mut buf = RingBuffer::new(100);
        for i in 0..1000 {
            buf.push(i);
        }
        assert_eq!(buf.len(), 100);
        let drained: Vec<_> = std::iter::from_fn(|| buf.pop()).collect();
        assert_eq!(drained, (900..1000).collect::<Vec<_>>());
    }

    #[test]
    fn evicted_values_are_dropped() {
        let tracker = Rc::new(());
        let mut buf = RingBuffer::new(2);
        buf.push(Rc::clone(&tracker));
        buf.push(Rc::clone(&tracker));
        assert_eq!(Rc::strong_count(&tracker), 3);
        buf.push(Rc::clone(&tracker)); // evicts one
        assert_eq!(Rc::strong_count(&tracker), 3);
        drop(buf);
        assert_eq!(Rc::strong_count(&tracker), 1);
    }

    #[test]
    fn works_with_owned_strings() {
        let mut buf = RingBuffer::new(2);
        buf.push(String::from("line 1"));
        buf.push(String::from("line 2"));
        buf.push(String::from("line 3"));
        assert_eq!(buf.pop().as_deref(), Some("line 2"));
        assert_eq!(buf.pop().as_deref(), Some("line 3"));
    }
}
