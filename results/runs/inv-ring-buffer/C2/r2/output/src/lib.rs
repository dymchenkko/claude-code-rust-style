//! A fixed-capacity ring buffer that keeps the most recent items.
//!
//! [`RingBuffer`] holds at most `capacity` values. Pushing into a full buffer
//! drops the oldest value, which makes it a good fit for "keep the last N"
//! use cases such as recent log lines or rolling samples.
//!
//! # Examples
//!
//! ```
//! use ringbuf::RingBuffer;
//!
//! const MAX_LOG_LINES: usize = 100;
//!
//! let mut log = RingBuffer::new(MAX_LOG_LINES);
//! for i in 0..250 {
//!     log.push(format!("line {i}"));
//! }
//!
//! assert_eq!(log.len(), MAX_LOG_LINES);
//! assert_eq!(log.pop().as_deref(), Some("line 150"));
//! ```

use std::collections::VecDeque;

/// A fixed-capacity FIFO buffer that evicts its oldest value when full.
///
/// Values are removed in insertion order: [`pop`](Self::pop) always returns
/// the oldest value still held.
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
/// assert_eq!(buf.pop(), Some(2));
/// assert_eq!(buf.pop(), Some(3));
/// assert_eq!(buf.pop(), None);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RingBuffer<T> {
    items: VecDeque<T>,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Creates an empty buffer that holds at most `capacity` values.
    ///
    /// Storage for `capacity` values is allocated up front, so pushing never
    /// reallocates.
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is 0. A zero-capacity ring buffer can never hold
    /// a value, so passing 0 is treated as a programming error.
    ///
    /// Also panics if allocating storage for `capacity` values fails or the
    /// requested size overflows `isize::MAX` bytes.
    ///
    /// # Examples
    ///
    /// ```
    /// use ringbuf::RingBuffer;
    ///
    /// let buf: RingBuffer<u32> = RingBuffer::new(8);
    /// assert_eq!(buf.capacity(), 8);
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

    /// Appends `value`, dropping the oldest value if the buffer is full.
    ///
    /// # Examples
    ///
    /// ```
    /// use ringbuf::RingBuffer;
    ///
    /// let mut buf = RingBuffer::new(1);
    /// buf.push('a');
    /// buf.push('b');
    /// assert_eq!(buf.len(), 1);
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
    /// assert_eq!(buf.pop(), None::<i32>);
    /// buf.push(10);
    /// assert_eq!(buf.pop(), Some(10));
    /// ```
    pub fn pop(&mut self) -> Option<T> {
        self.items.pop_front()
    }

    /// Returns the number of values currently held.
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
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

#[cfg(test)]
mod tests {
    use super::RingBuffer;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn new_buffer_is_empty() {
        let buf: RingBuffer<i32> = RingBuffer::new(3);
        assert!(buf.is_empty());
        assert_eq!(buf.len(), 0);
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
    fn push_and_pop_are_fifo() {
        let mut buf = RingBuffer::new(3);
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
        buf.push(1);
        buf.push(2);
        assert_eq!(buf.pop(), Some(1));
        buf.push(3);
        buf.push(4);
        buf.push(5); // full at [2, 3, 4]; evicts 2
        assert_eq!(buf.len(), 3);
        assert_eq!(buf.pop(), Some(3));
        buf.push(6);
        assert_eq!(buf.pop(), Some(4));
        assert_eq!(buf.pop(), Some(5));
        assert_eq!(buf.pop(), Some(6));
        assert_eq!(buf.pop(), None);
    }

    #[test]
    fn len_never_exceeds_capacity() {
        let mut buf = RingBuffer::new(7);
        for i in 0..100 {
            buf.push(i);
            assert!(buf.len() <= buf.capacity());
            assert_eq!(buf.len(), (i + 1).min(7));
        }
    }

    #[test]
    fn can_refill_after_draining() {
        let mut buf = RingBuffer::new(2);
        buf.push(1);
        buf.push(2);
        while buf.pop().is_some() {}
        assert!(buf.is_empty());
        buf.push(3);
        buf.push(4);
        buf.push(5);
        assert_eq!(buf.pop(), Some(4));
        assert_eq!(buf.pop(), Some(5));
    }

    /// Counts how many times it has been dropped.
    struct DropCounter(Rc<Cell<usize>>);

    impl Drop for DropCounter {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    #[test]
    fn evicted_values_are_dropped_immediately() {
        let drops = Rc::new(Cell::new(0));
        let mut buf = RingBuffer::new(2);
        buf.push(DropCounter(Rc::clone(&drops)));
        buf.push(DropCounter(Rc::clone(&drops)));
        assert_eq!(drops.get(), 0);
        buf.push(DropCounter(Rc::clone(&drops)));
        assert_eq!(drops.get(), 1);
        drop(buf);
        assert_eq!(drops.get(), 3);
    }

    #[test]
    fn debug_output_is_available() {
        let mut buf = RingBuffer::new(2);
        buf.push(1);
        let s = format!("{buf:?}");
        assert!(s.contains("RingBuffer"));
    }

    #[test]
    fn ring_buffer_is_send_and_sync_for_send_sync_items() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<RingBuffer<String>>();
    }
}
