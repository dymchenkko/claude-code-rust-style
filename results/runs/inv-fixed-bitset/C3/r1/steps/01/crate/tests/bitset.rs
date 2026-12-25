use bitset::BitSet;

#[test]
fn new_set_is_all_clear() {
    let set = BitSet::new(130);
    assert_eq!(set.len(), 130);
    assert_eq!(set.count(), 0);
    assert!((0..130).all(|i| !set.contains(i)));
}

#[test]
fn zero_length_set() {
    let set = BitSet::new(0);
    assert_eq!(set.len(), 0);
    assert_eq!(set.count(), 0);
}

#[test]
fn insert_and_remove_report_prior_state() {
    let mut set = BitSet::new(10);
    assert!(set.insert(4));
    assert!(!set.insert(4));
    assert!(set.contains(4));
    assert!(set.remove(4));
    assert!(!set.remove(4));
    assert!(!set.contains(4));
}

#[test]
fn bits_are_independent_across_word_boundaries() {
    // Indices straddling the 64-bit word boundaries, plus first and last.
    let len = 200;
    let picked = [0, 1, 62, 63, 64, 65, 127, 128, 199];
    let mut set = BitSet::new(len);
    for &i in &picked {
        set.insert(i);
    }

    assert_eq!(set.count(), picked.len());
    for i in 0..len {
        assert_eq!(set.contains(i), picked.contains(&i), "bit {i}");
    }

    set.remove(64);
    assert!(set.contains(63));
    assert!(set.contains(65));
    assert_eq!(set.count(), picked.len() - 1);
}

#[test]
fn fill_and_drain_every_slot() {
    for len in [1, 63, 64, 65, 128, 129] {
        let mut set = BitSet::new(len);
        for i in 0..len {
            set.insert(i);
        }
        assert_eq!(set.count(), len, "len {len}");
        for i in 0..len {
            set.remove(i);
        }
        assert_eq!(set.count(), 0, "len {len}");
    }
}

#[test]
fn equality_reflects_contents() {
    let mut a = BitSet::new(70);
    let mut b = BitSet::new(70);
    assert_eq!(a, b);
    a.insert(69);
    assert_ne!(a, b);
    b.insert(69);
    assert_eq!(a, b);
    assert_ne!(BitSet::new(70), BitSet::new(71));
}

#[test]
#[should_panic(expected = "index is 8 but len is 8")]
fn insert_out_of_range_panics() {
    BitSet::new(8).insert(8);
}

#[test]
#[should_panic(expected = "index is 64 but len is 64")]
fn remove_out_of_range_panics() {
    BitSet::new(64).remove(64);
}

#[test]
#[should_panic(expected = "index is 5 but len is 3")]
fn contains_out_of_range_panics() {
    let _ = BitSet::new(3).contains(5);
}

#[test]
#[should_panic(expected = "index is 0 but len is 0")]
fn empty_set_rejects_any_index() {
    BitSet::new(0).insert(0);
}
