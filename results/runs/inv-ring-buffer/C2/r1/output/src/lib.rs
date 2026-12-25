//! A fixed-capacity ring buffer.
//!
//! [`RingBuffer`] keeps the most recent `N` values pushed into it. Once it is
//! full, every further [`push`](RingBuffer::push) evicts the oldest value, which
//! makes it a good fit for things like "the last 100 log lines".
//!
//! # Examples
//!
//! ```
//! use ringbuf::RingBuffer;
//!
//! let mut recent = RingBuffer::new(2);
//! recent.push("a");
//! recent.push("b");
//! recent.push("c"); // evicts "a"
//!
//! assert_eq!(recent.pop(), Some("b"));
//! assert_eq!(recent.pop(), Some("c"));
//! assert_eq!(recent.pop(), None);
//! ```

use std::collections::VecDeque;

/// A FIFO buffer with a fixed capacity that drops its oldest value when full.
///
/// Values are removed in the order they were pushed (oldest first). The buffer
/// never holds more than [`capacity`](Self::capacity) values; pushing into a
/// full buffer drops the oldest value to make room.
///
/// Storage for `capacity` values is allocated once in [`new`](Self::new);
/// `push` and `pop` never reallocate.
///
/// # Examples
///
/// ```
/// use ringbuf::RingBuffer;
///
/// const MAX_LOG_LINES: usize = 3;
///
/// let mut log = RingBuffer::new(MAX_LOG_LINES);
/// for line in ["one", "two", "three", "four"] {
///     log.push(line);
/// }
///
/// assert_eq!(log.len(), 3);
/// assert_eq!(log.pop(), Some("two"));
/// ```
#[derive(Debug, Clone)]
pub struct RingBuffer<T> {
    items: VecDeque<T>,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Creates an empty buffer that holds at most `capacity` values.
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is `0`. A zero-capacity ring buffer cannot hold
    /// anything, so asking for one is a programming error rather than a
    /// recoverable condition.
    ///
    /// # Examples
    ///
    /// ```
    /// use ringbuf::RingBuffer;
    ///
    /// let buf: RingBuffer<u32> = RingBuffer::new(100);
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

    /// Appends `value` as the newest element.
    ///
    /// If the buffer is already full, the oldest value is dropped first to make
    /// room.
    ///
    /// # Examples
    ///
    /// ```
    /// use ringbuf::RingBuffer;
    ///
    /// let mut buf = RingBuffer::new(1);
    /// buf.push(1);
    /// buf.push(2); // drops 1
    /// assert_eq!(buf.pop(), Some(2));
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
    /// buf.push('x');
    /// assert_eq!(buf.pop(), Some('x'));
    /// ```
    pub fn pop(&mut self) -> Option<T> {
        self.items.pop_front()
    }

    /// Returns the number of values currently in the buffer.
    ///
    /// This is always at most [`capacity`](Self::capacity).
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
    ///
    /// This is the value passed to [`new`](Self::new) and never changes.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

#[cfg(test)]
mod tests {
    use super::RingBuffer;
    use std::rc::Rc;

    #[test]
    fn new_is_empty_with_requested_capacity() {
        let buf: RingBuffer<i32> = RingBuffer::new(5);
        assert_eq!(buf.len(), 0);
        assert!(buf.is_empty());
        assert_eq!(buf.capacity(), 5);
    }

    #[test]
    #[should_panic(expected = "capacity must be greater than 0")]
    fn new_with_zero_capacity_panics() {
        let _ = RingBuffer::<i32>::new(0);
    }

    #[test]
    fn pop_on_empty_returns_none() {
        let mut buf: RingBuffer<i32> = RingBuffer::new(3);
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
        buf.push("c");
        assert_eq!(buf.len(), 1);
        assert_eq!(buf.pop(), Some("c"));
        assert!(buf.is_empty());
    }

    #[test]
    fn interleaved_push_and_pop_wraps_correctly() {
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
            assert!(buf.len() <= buf.capacity());
        }
        while let Some(v) = buf.pop() {
            assert_eq!(Some(v), expected.pop_front());
        }
        assert!(expected.is_empty());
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
    fn clone_is_independent() {
        let mut a = RingBuffer::new(2);
        a.push(1);
        let mut b = a.clone();
        b.push(2);
        assert_eq!(a.len(), 1);
        assert_eq!(b.len(), 2);
    }

    #[test]
    fn is_send_and_sync_when_t_is() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<RingBuffer<String>>();
    }

    #[test]
    fn debug_is_implemented() {
        let mut buf = RingBuffer::new(2);
        buf.push(7);
        let s = format!("{buf:?}");
        assert!(s.contains("RingBuffer"));
        assert!(s.contains('7'));
    }
}
