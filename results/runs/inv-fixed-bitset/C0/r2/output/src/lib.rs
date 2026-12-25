//! A fixed-size bit set.

const WORD_BITS: usize = u64::BITS as usize;

/// A set of `len` bits, stored compactly in `u64` words.
///
/// Indices must be in `0..len`. Out-of-range indices panic (like slice
/// indexing) rather than silently touching the padding bits in the last word,
/// which would corrupt [`count`](BitSet::count).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BitSet {
    words: Vec<u64>,
    len: usize,
}

impl BitSet {
    /// Creates a set of `len` bits, all clear.
    pub fn new(len: usize) -> Self {
        Self {
            words: vec![0; len.div_ceil(WORD_BITS)],
            len,
        }
    }

    /// Sets bit `i`. Returns `true` if the bit was previously clear.
    ///
    /// # Panics
    /// Panics if `i >= self.len()`.
    pub fn insert(&mut self, i: usize) -> bool {
        let (w, mask) = self.locate(i);
        let was_clear = self.words[w] & mask == 0;
        self.words[w] |= mask;
        was_clear
    }

    /// Clears bit `i`. Returns `true` if the bit was previously set.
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

    /// Number of set bits.
    pub fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// Total number of bits in the set (set or clear).
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the set has zero bits of capacity.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn locate(&self, i: usize) -> (usize, u64) {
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
        assert!(!s.insert(3), "second insert reports already set");
        assert!(s.contains(3));
        assert!(!s.contains(4));
        assert_eq!(s.count(), 1);

        assert!(s.remove(3));
        assert!(!s.remove(3), "second remove reports already clear");
        assert!(!s.contains(3));
        assert_eq!(s.count(), 0);
    }

    #[test]
    fn word_boundaries() {
        let mut s = BitSet::new(129);
        for i in [0, 63, 64, 127, 128] {
            s.insert(i);
        }
        assert_eq!(s.count(), 5);
        for i in 0..129 {
            assert_eq!(s.contains(i), [0, 63, 64, 127, 128].contains(&i), "bit {i}");
        }
        s.remove(64);
        assert!(s.contains(63) && !s.contains(64) && s.contains(127));
        assert_eq!(s.count(), 4);
    }

    #[test]
    fn fill_all() {
        for len in [1, 63, 64, 65, 200] {
            let mut s = BitSet::new(len);
            for i in 0..len {
                s.insert(i);
            }
            assert_eq!(s.count(), len);
            for i in 0..len {
                s.remove(i);
            }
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
    fn zero_length() {
        let s = BitSet::new(0);
        assert_eq!(s.len(), 0);
        assert!(s.is_empty());
        assert_eq!(s.count(), 0);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn insert_out_of_range_panics_even_within_last_word() {
        // Bit 10 lives in the same word as bits 0..10, so without the bounds
        // check it would silently be set and inflate count().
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
        BitSet::new(5).remove(100);
    }
}
