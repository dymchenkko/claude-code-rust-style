#[macro_use]
mod support;

use ringbuf::RingBuffer;

#[test]
fn fifo_order() {
    let mut rb = v!(RingBuffer::new(3));
    let _ = rb.push(1);
    let _ = rb.push(2);
    assert_eq!(rb.len(), 2);
    assert_eq!(rb.pop(), Some(1));
    assert_eq!(rb.pop(), Some(2));
    assert_eq!(rb.pop(), None);
}

#[test]
fn overwrites_oldest_when_full() {
    let mut rb = v!(RingBuffer::new(2));
    for i in 1..=5 {
        let _ = rb.push(i);
    }
    assert_eq!(rb.len(), 2);
    assert_eq!(rb.pop(), Some(4));
    assert_eq!(rb.pop(), Some(5));
}

#[test]
fn capacity_one_and_owned_values() {
    let mut rb = v!(RingBuffer::new(1));
    let _ = rb.push(String::from("a"));
    let _ = rb.push(String::from("b"));
    assert_eq!(rb.pop().as_deref(), Some("b"));
    assert!(rb.is_empty());
}
