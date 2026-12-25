//! Integration tests for `RingBuffer`.

use std::cell::Cell;
use std::rc::Rc;

use ringbuf::RingBuffer;

#[test]
fn new_buffer_is_empty() {
    let mut buf: RingBuffer<u32> = RingBuffer::new(3);
    assert!(buf.is_empty());
    assert_eq!(buf.len(), 0);
    assert_eq!(buf.capacity(), 3);
    assert_eq!(buf.pop(), None);
}

#[test]
#[should_panic(expected = "capacity must be greater than 0")]
fn zero_capacity_panics() {
    let _ = RingBuffer::<u32>::new(0);
}

#[test]
fn pops_in_fifo_order_below_capacity() {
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
fn push_when_full_evicts_oldest() {
    let mut buf = RingBuffer::new(3);
    for i in 1..=5 {
        buf.push(i);
    }
    assert_eq!(buf.len(), 3);
    assert_eq!(buf.pop(), Some(3));
    assert_eq!(buf.pop(), Some(4));
    assert_eq!(buf.pop(), Some(5));
    assert_eq!(buf.pop(), None);
}

#[test]
fn len_never_exceeds_capacity() {
    let mut buf = RingBuffer::new(4);
    for i in 0..100 {
        buf.push(i);
        assert!(buf.len() <= buf.capacity());
    }
    assert_eq!(buf.len(), 4);
    assert_eq!(buf.capacity(), 4);
}

#[test]
fn capacity_one_keeps_only_latest() {
    let mut buf = RingBuffer::new(1);
    buf.push("a");
    buf.push("b");
    buf.push("c");
    assert_eq!(buf.len(), 1);
    assert_eq!(buf.pop(), Some("c"));
    assert_eq!(buf.pop(), None);
}

#[test]
fn interleaved_push_and_pop_wraps_correctly() {
    let mut buf = RingBuffer::new(3);
    buf.push(1);
    buf.push(2);
    assert_eq!(buf.pop(), Some(1));
    buf.push(3);
    buf.push(4);
    // Full now: [2, 3, 4]. Next push evicts 2.
    buf.push(5);
    assert_eq!(buf.pop(), Some(3));
    buf.push(6);
    assert_eq!(buf.pop(), Some(4));
    assert_eq!(buf.pop(), Some(5));
    assert_eq!(buf.pop(), Some(6));
    assert_eq!(buf.pop(), None);
}

#[test]
fn buffer_is_reusable_after_draining() {
    let mut buf = RingBuffer::new(2);
    buf.push(1);
    buf.push(2);
    assert_eq!(buf.pop(), Some(1));
    assert_eq!(buf.pop(), Some(2));
    buf.push(3);
    assert_eq!(buf.len(), 1);
    assert_eq!(buf.pop(), Some(3));
}

/// Increments a shared counter when dropped.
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
fn clone_is_independent() {
    let mut original = RingBuffer::new(2);
    original.push(1);
    let mut copy = original.clone();
    copy.push(2);
    copy.push(3);

    assert_eq!(original.len(), 1);
    assert_eq!(original.pop(), Some(1));
    assert_eq!(copy.pop(), Some(2));
    assert_eq!(copy.pop(), Some(3));
}
