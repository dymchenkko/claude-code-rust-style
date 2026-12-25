//! Integration tests for `RingBuffer`.

use std::cell::Cell;
use std::rc::Rc;

use ringbuf::RingBuffer;

#[test]
fn new_buffer_is_empty_with_requested_capacity() {
    let buffer: RingBuffer<i32> = RingBuffer::new(3);
    assert!(buffer.is_empty());
    assert_eq!(buffer.len(), 0);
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
fn pops_in_fifo_order_when_not_full() {
    let mut buffer = RingBuffer::new(5);
    for i in 1..=3 {
        buffer.push(i);
    }
    assert_eq!(buffer.len(), 3);
    assert_eq!(buffer.pop(), Some(1));
    assert_eq!(buffer.pop(), Some(2));
    assert_eq!(buffer.pop(), Some(3));
    assert_eq!(buffer.pop(), None);
    assert!(buffer.is_empty());
}

#[test]
fn push_when_full_keeps_most_recent_values() {
    let mut buffer = RingBuffer::new(3);
    for i in 1..=10 {
        buffer.push(i);
        assert!(buffer.len() <= buffer.capacity());
    }
    assert_eq!(buffer.len(), 3);
    assert_eq!(buffer.pop(), Some(8));
    assert_eq!(buffer.pop(), Some(9));
    assert_eq!(buffer.pop(), Some(10));
    assert_eq!(buffer.pop(), None);
}

#[test]
fn capacity_one_holds_only_latest_value() {
    let mut buffer = RingBuffer::new(1);
    buffer.push("a");
    buffer.push("b");
    assert_eq!(buffer.len(), 1);
    assert_eq!(buffer.pop(), Some("b"));
    assert!(buffer.is_empty());
}

#[test]
fn interleaved_push_and_pop_wraps_correctly() {
    let mut buffer = RingBuffer::new(3);
    buffer.push(1);
    buffer.push(2);
    assert_eq!(buffer.pop(), Some(1));
    buffer.push(3);
    buffer.push(4);
    buffer.push(5); // full: evicts 2
    assert_eq!(buffer.len(), 3);
    assert_eq!(buffer.pop(), Some(3));
    buffer.push(6);
    assert_eq!(buffer.pop(), Some(4));
    assert_eq!(buffer.pop(), Some(5));
    assert_eq!(buffer.pop(), Some(6));
    assert_eq!(buffer.pop(), None);
}

#[test]
fn capacity_is_unchanged_by_operations() {
    let mut buffer = RingBuffer::new(2);
    for i in 0..5 {
        buffer.push(i);
    }
    buffer.pop();
    assert_eq!(buffer.capacity(), 2);
}

/// Increments a shared counter when dropped.
#[derive(Debug)]
struct DropCounter(Rc<Cell<usize>>);

impl Drop for DropCounter {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn evicted_values_are_dropped_immediately() {
    let drops = Rc::new(Cell::new(0));
    let mut buffer = RingBuffer::new(2);
    buffer.push(DropCounter(Rc::clone(&drops)));
    buffer.push(DropCounter(Rc::clone(&drops)));
    assert_eq!(drops.get(), 0);

    buffer.push(DropCounter(Rc::clone(&drops)));
    assert_eq!(drops.get(), 1);

    drop(buffer);
    assert_eq!(drops.get(), 3);
}
