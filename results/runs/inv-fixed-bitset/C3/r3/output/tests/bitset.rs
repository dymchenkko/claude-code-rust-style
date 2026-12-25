use bitset::BitSet;

#[test]
fn new_set_is_all_clear() {
    let set = BitSet::new(130);
    assert_eq!(set.len(), 130);
    assert_eq!(set.count(), 0);
    assert!((0..130).all(|i| !set.contains(i)));
}

#[test]
fn insert_and_remove_report_previous_state() {
    let mut set = BitSet::new(10);
    assert!(set.insert(5));
    assert!(!set.insert(5));
    assert!(set.remove(5));
    assert!(!set.remove(5));
}

#[test]
fn bits_are_independent_across_word_boundaries() {
    let mut set = BitSet::new(200);
    let picked = [0, 1, 63, 64, 65, 127, 128, 199];
    for &i in &picked {
        set.insert(i);
    }
    assert_eq!(set.count(), picked.len());
    for i in 0..200 {
        assert_eq!(set.contains(i), picked.contains(&i), "bit {i}");
    }

    set.remove(64);
    assert!(!set.contains(64));
    assert!(set.contains(63));
    assert!(set.contains(65));
    assert_eq!(set.count(), picked.len() - 1);
}

#[test]
fn fill_and_drain_every_bit() {
    // Non-multiple of 64 so the last word is partial.
    let len = 100;
    let mut set = BitSet::new(len);
    for i in 0..len {
        set.insert(i);
        assert_eq!(set.count(), i + 1);
    }
    for i in 0..len {
        set.remove(i);
        assert_eq!(set.count(), len - i - 1);
    }
}

#[test]
fn zero_length_set() {
    let set = BitSet::new(0);
    assert_eq!(set.len(), 0);
    assert!(set.is_empty());
    assert_eq!(set.count(), 0);
}

#[test]
fn equality_depends_on_contents_and_len() {
    let mut a = BitSet::new(70);
    let mut b = BitSet::new(70);
    a.insert(66);
    assert_ne!(a, b);
    b.insert(66);
    assert_eq!(a, b);
    assert_ne!(BitSet::new(70), BitSet::new(71));
}

#[test]
#[should_panic(expected = "index is 64 but len is 64")]
fn insert_out_of_range_panics() {
    // Exactly one full word; index 64 would land in a nonexistent word.
    BitSet::new(64).insert(64);
}

#[test]
#[should_panic(expected = "index is 10 but len is 10")]
fn contains_in_padding_bits_panics() {
    // Index 10 is inside the backing word but outside the set.
    let _ = BitSet::new(10).contains(10);
}

#[test]
#[should_panic(expected = "index is 3 but len is 3")]
fn remove_out_of_range_panics() {
    BitSet::new(3).remove(3);
}
