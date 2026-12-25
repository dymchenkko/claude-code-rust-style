//! A fixed-size bit set.

const WORD_BITS: usize = u64::BITS as usize;

/// A set of `len` bits, stored compactly in `u64` words.
///
/// Valid indices are `0..len`. Passing an index `>= len` to [`insert`],
/// [`remove`], or [`contains`] is a caller bug and panics, the same way
/// out-of-bounds slice indexing does.
///
/// [`insert`]: BitSet::insert
/// [`remove`]: BitSet::remove
/// [`contains`]: BitSet::contains
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BitSet {
    // Invariant: bits at positions >= `len` in the last word are always zero,
    // so `count` can sum popcounts without masking.
    words: Box<[u64]>,
    len: usize,
}

impl BitSet {
    /// Creates a set of `len` bits, all clear.
    pub fn new(len: usize) -> Self {
        Self {
            words: vec![0; len.div_ceil(WORD_BITS)].into_boxed_slice(),
            len,
        }
    }

    /// Sets bit `i`. Returns `true` if it was previously clear.
    ///
    /// # Panics
    /// Panics if `i >= self.len()`.
    pub fn insert(&mut self, i: usize) -> bool {
        let (w, mask) = self.locate(i);
        let was_clear = self.words[w] & mask == 0;
        self.words[w] |= mask;
        was_clear
    }

    /// Clears bit `i`. Returns `true` if it was previously set.
    ///
    /// # Panics
    /// Panics if `i >= self.len()`.
    pub fn remove(&mut self, i: usize) -> bool {
        let (w, mask) = self.locate(i);
        let was_set = self.words[w] & mask != 0;
        self.words[w] &= !mask;
        was_set
    }

    /// Reports whether bit `i` is set.
    ///
    /// # Panics
    /// Panics if `i >= self.len()`.
    pub fn contains(&self, i: usize) -> bool {
        let (w, mask) = self.locate(i);
        self.words[w] & mask != 0
    }

    /// Returns the number of set bits.
    pub fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// Returns the number of bits in the set (set or clear).
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the set has zero bits of capacity.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn locate(&self, i: usize) -> (usize, u64) {
        // Explicit check: without it, an index in the padding of the last
        // word would silently succeed and corrupt `count`.
        assert!(
            i < self.len,
            "bit index {i} out of range for BitSet of length {}",
            self.len
        );
        (i / WORD_BITS, 1u64 << (i % WORD_BITS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_is_all_clear() {
        let s = BitSet::new(130);
        assert_eq!(s.len(), 130);
        assert_eq!(s.count(), 0);
        assert!((0..130).all(|i| !s.contains(i)));
    }

    #[test]
    fn insert_remove_contains() {
        let mut s = BitSet::new(10);
        assert!(s.insert(3));
        assert!(!s.insert(3));
        assert!(s.contains(3));
        assert!(!s.contains(2));
        assert_eq!(s.count(), 1);
        assert!(s.remove(3));
        assert!(!s.remove(3));
        assert!(!s.contains(3));
        assert_eq!(s.count(), 0);
    }

    #[test]
    fn word_boundaries() {
        let mut s = BitSet::new(129);
        for i in [0, 63, 64, 127, 128] {
            assert!(s.insert(i));
        }
        assert_eq!(s.count(), 5);
        for i in 0..129 {
            assert_eq!(s.contains(i), [0, 63, 64, 127, 128].contains(&i), "bit {i}");
        }
    }

    #[test]
    fn fill_all() {
        for len in [1, 63, 64, 65, 200] {
            let mut s = BitSet::new(len);
            (0..len).for_each(|i| {
                s.insert(i);
            });
            assert_eq!(s.count(), len);
            (0..len).for_each(|i| {
                s.remove(i);
            });
            assert_eq!(s.count(), 0);
        }
    }

    #[test]
    fn compact_storage() {
        assert_eq!(BitSet::new(0).words.len(), 0);
        assert_eq!(BitSet::new(64).words.len(), 1);
        assert_eq!(BitSet::new(65).words.len(), 2);
    }

    #[test]
    fn zero_len() {
        let s = BitSet::new(0);
        assert_eq!(s.len(), 0);
        assert!(s.is_empty());
        assert_eq!(s.count(), 0);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn insert_out_of_range_in_padding_panics() {
        // Index 10 lives inside the first word's padding; must still panic.
        BitSet::new(10).insert(10);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn contains_out_of_range_panics() {
        BitSet::new(64).contains(64);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn remove_out_of_range_panics() {
        BitSet::new(0).remove(0);
    }
}
