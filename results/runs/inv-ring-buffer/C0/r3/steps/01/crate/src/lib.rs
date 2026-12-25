//! A fixed-capacity ring buffer.
//!
//! [`RingBuffer`] keeps the most recent `N` items pushed into it. When it is
//! full, pushing a new item evicts the oldest one.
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

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::collections::VecDeque;

/// A FIFO buffer with a fixed capacity that drops its oldest value when a
/// new value is pushed while full.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RingBuffer<T> {
    items: VecDeque<T>,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Creates an empty buffer that holds at most `capacity` values.
    ///
    /// Storage for all `capacity` values is allocated up front, so `push`
    /// never reallocates.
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

    /// Appends `value` as the newest element.
    ///
    /// If the buffer is full, the oldest value is removed and dropped first.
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

    /// Returns the number of values currently stored.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` if the buffer holds no values.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns the maximum number of values the buffer can hold.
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
    fn pop_on_empty_returns_none() {
        let mut buf: RingBuffer<i32> = RingBuffer::new(2);
        assert_eq!(buf.pop(), None);
        assert!(buf.is_empty());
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
    }

    #[test]
    fn push_when_full_evicts_oldest() {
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
        assert!(buf.is_empty());
    }

    #[test]
    fn interleaved_push_and_pop_wraps_correctly() {
        let mut buf = RingBuffer::new(3);
        buf.push(1);
        buf.push(2);
        assert_eq!(buf.pop(), Some(1));
        buf.push(3);
        buf.push(4);
        assert_eq!(buf.len(), 3);
        buf.push(5); // evicts 2
        assert_eq!(buf.pop(), Some(3));
        buf.push(6);
        assert_eq!(buf.pop(), Some(4));
        assert_eq!(buf.pop(), Some(5));
        assert_eq!(buf.pop(), Some(6));
        assert_eq!(buf.pop(), None);
    }

    #[test]
    fn many_wraparounds_keep_last_n() {
        let mut buf = RingBuffer::new(100);
        for i in 0..10_000 {
            buf.push(i);
            assert!(buf.len() <= 100);
        }
        assert_eq!(buf.len(), 100);
        let drained: Vec<_> = std::iter::from_fn(|| buf.pop()).collect();
        assert_eq!(drained, (9_900..10_000).collect::<Vec<_>>());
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
        let mut buf = RingBuffer::new(2);
        buf.push(DropCounter(drops.clone()));
        buf.push(DropCounter(drops.clone()));
        assert_eq!(drops.get(), 0);
        buf.push(DropCounter(drops.clone()));
        assert_eq!(drops.get(), 1);
        drop(buf);
        assert_eq!(drops.get(), 3);
    }

    #[test]
    fn works_with_owned_strings() {
        let mut log = RingBuffer::new(2);
        log.push(String::from("line 1"));
        log.push(String::from("line 2"));
        log.push(String::from("line 3"));
        assert_eq!(log.pop().as_deref(), Some("line 2"));
        assert_eq!(log.pop().as_deref(), Some("line 3"));
    }
}
