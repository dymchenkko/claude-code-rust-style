#[macro_use]
mod support;

use bitset::BitSet;

#[test]
fn set_and_clear_bits() {
    let mut set = v!(BitSet::new(130));
    assert_eq!(set.len(), 130);
    assert_eq!(set.count(), 0);
    for i in [0, 63, 64, 129] {
        let _ = set.insert(i);
    }
    assert_eq!(set.count(), 4);
    let present: bool = v!(set.contains(64));
    assert!(present);
    let absent: bool = v!(set.contains(65));
    assert!(!absent);
    let _ = set.remove(64);
    let present: bool = v!(set.contains(64));
    assert!(!present);
    assert_eq!(set.count(), 3);
}

#[test]
fn inserting_twice_counts_once() {
    let mut set = v!(BitSet::new(8));
    let _ = set.insert(3);
    let _ = set.insert(3);
    assert_eq!(set.count(), 1);
}
