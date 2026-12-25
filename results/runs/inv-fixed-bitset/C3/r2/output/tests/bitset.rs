//! Integration tests for `BitSet`.

use bitset::BitSet;

#[test]
fn new_set_is_all_clear() {
    let set = BitSet::new(130);
    assert_eq!(set.len(), 130);
    assert_eq!(set.count(), 0);
    assert!(set.is_empty());
    assert!((0..130).all(|i| !set.contains(i)));
}

#[test]
fn zero_length_set() {
    let set = BitSet::new(0);
    assert_eq!(set.len(), 0);
    assert_eq!(set.count(), 0);
    assert!(set.is_empty());
}

#[test]
fn insert_reports_whether_bit_was_newly_set() {
    let mut set = BitSet::new(10);
    assert!(set.insert(4));
    assert!(!set.insert(4));
    assert!(set.contains(4));
    assert_eq!(set.count(), 1);
}

#[test]
fn remove_reports_whether_bit_was_set() {
    let mut set = BitSet::new(10);
    assert!(!set.remove(4));
    set.insert(4);
    assert!(set.remove(4));
    assert!(!set.contains(4));
    assert_eq!(set.count(), 0);
}

#[test]
fn bits_are_independent_across_word_boundaries() {
    // Indices straddling the 64-bit word boundaries.
    let mut set = BitSet::new(200);
    let picked = [0, 63, 64, 127, 128, 199];
    for &i in &picked {
        set.insert(i);
    }
    for i in 0..200 {
        assert_eq!(set.contains(i), picked.contains(&i), "bit {i}");
    }
    assert_eq!(set.count(), picked.len());

    set.remove(64);
    assert!(set.contains(63));
    assert!(!set.contains(64));
    assert!(set.contains(127));
    assert_eq!(set.count(), picked.len() - 1);
}

#[test]
fn fill_and_drain_every_bit() {
    // A length that is not a multiple of the word size exercises the tail.
    let len = 70;
    let mut set = BitSet::new(len);
    for i in 0..len {
        set.insert(i);
        assert_eq!(set.count(), i + 1);
    }
    for i in 0..len {
        set.remove(i);
        assert_eq!(set.count(), len - i - 1);
    }
    assert!(set.is_empty());
}

#[test]
fn equal_contents_compare_equal() {
    let mut a = BitSet::new(20);
    let mut b = BitSet::new(20);
    a.insert(3);
    assert_ne!(a, b);
    b.insert(3);
    assert_eq!(a, b);
}

#[test]
#[should_panic(expected = "bit index out of range: index is 70 but len is 70")]
fn insert_at_len_panics() {
    BitSet::new(70).insert(70);
}

#[test]
#[should_panic(expected = "bit index out of range")]
fn insert_in_unused_word_tail_panics() {
    // Index 100 fits in the second backing word but is beyond `len`.
    BitSet::new(70).insert(100);
}

#[test]
#[should_panic(expected = "bit index out of range")]
fn remove_out_of_range_panics() {
    BitSet::new(5).remove(5);
}

#[test]
#[should_panic(expected = "bit index out of range")]
fn contains_out_of_range_panics() {
    let _ = BitSet::new(5).contains(5);
}

#[test]
#[should_panic(expected = "bit index out of range")]
fn any_index_on_empty_set_panics() {
    let _ = BitSet::new(0).contains(0);
}
