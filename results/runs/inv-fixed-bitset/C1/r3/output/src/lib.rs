//! A fixed-size bit set.

/// Number of bits stored in each backing word.
const WORD_BITS: usize = u64::BITS as usize;

/// A set of bits with a size fixed at construction.
///
/// Bits are stored compactly in `u64` words. Valid indices are `0..len()`;
/// every method that takes an index panics if it is out of range, the same
/// way slice indexing does. An out-of-range index means the caller's slot
/// numbering is broken, so it is reported loudly instead of being ignored.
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

    /// Sets bit `i`.
    ///
    /// Returns `true` if the bit was previously clear.
    ///
    /// # Panics
    ///
    /// Panics if `i >= self.len()`.
    pub fn insert(&mut self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        let was_clear = self.words[word] & mask == 0;
        self.words[word] |= mask;
        was_clear
    }

    /// Clears bit `i`.
    ///
    /// Returns `true` if the bit was previously set.
    ///
    /// # Panics
    ///
    /// Panics if `i >= self.len()`.
    pub fn remove(&mut self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        let was_set = self.words[word] & mask != 0;
        self.words[word] &= !mask;
        was_set
    }

    /// Returns whether bit `i` is set.
    ///
    /// # Panics
    ///
    /// Panics if `i >= self.len()`.
    pub fn contains(&self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        self.words[word] & mask != 0
    }

    /// Returns the number of set bits.
    pub fn count(&self) -> usize {
        // Bits past `len` in the last word are never set, so a plain
        // popcount over all words is exact.
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// Returns the number of bits in the set, set or clear.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the set holds zero bits.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the word index and bit mask for bit `i`.
    ///
    /// # Panics
    ///
    /// Panics if `i >= self.len()`.
    fn locate(&self, i: usize) -> (usize, u64) {
        assert!(
            i < self.len,
            "bit index {i} out of range for BitSet of length {}",
            self.len
        );
        (i / WORD_BITS, 1 << (i % WORD_BITS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_set_is_all_clear() {
        let set = BitSet::new(100);
        assert_eq!(set.len(), 100);
        assert_eq!(set.count(), 0);
        assert!((0..100).all(|i| !set.contains(i)));
    }

    #[test]
    fn zero_length_set() {
        let set = BitSet::new(0);
        assert_eq!(set.len(), 0);
        assert!(set.is_empty());
        assert_eq!(set.count(), 0);
    }

    #[test]
    fn insert_reports_whether_bit_was_clear() {
        let mut set = BitSet::new(10);
        assert!(set.insert(3));
        assert!(!set.insert(3));
        assert!(set.contains(3));
        assert_eq!(set.count(), 1);
    }

    #[test]
    fn remove_reports_whether_bit_was_set() {
        let mut set = BitSet::new(10);
        assert!(!set.remove(3));
        set.insert(3);
        assert!(set.remove(3));
        assert!(!set.remove(3));
        assert!(!set.contains(3));
        assert_eq!(set.count(), 0);
    }

    #[test]
    fn bits_are_independent() {
        let mut set = BitSet::new(10);
        set.insert(2);
        set.insert(5);
        assert!(!set.contains(1));
        assert!(!set.contains(3));
        assert!(!set.contains(4));
        assert!(!set.contains(6));
        set.remove(2);
        assert!(set.contains(5));
    }

    #[test]
    fn word_boundaries() {
        let len = 3 * WORD_BITS + 1;
        let mut set = BitSet::new(len);
        let edges = [
            0,
            WORD_BITS - 1,
            WORD_BITS,
            2 * WORD_BITS - 1,
            2 * WORD_BITS,
            len - 1,
        ];
        for &i in &edges {
            assert!(set.insert(i));
        }
        assert_eq!(set.count(), edges.len());
        for i in 0..len {
            assert_eq!(set.contains(i), edges.contains(&i), "bit {i}");
        }
    }

    #[test]
    fn fill_and_drain_exact_multiple_of_word() {
        let len = 2 * WORD_BITS;
        let mut set = BitSet::new(len);
        for i in 0..len {
            set.insert(i);
        }
        assert_eq!(set.count(), len);
        for i in 0..len {
            set.remove(i);
        }
        assert_eq!(set.count(), 0);
    }

    #[test]
    fn fill_partial_last_word() {
        let mut set = BitSet::new(70);
        for i in 0..70 {
            set.insert(i);
        }
        assert_eq!(set.count(), 70);
    }

    #[test]
    #[should_panic(expected = "bit index 10 out of range for BitSet of length 10")]
    fn insert_out_of_range_panics() {
        BitSet::new(10).insert(10);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn insert_in_last_word_padding_panics() {
        // Index 63 lives in an allocated word but is past `len`; it must not
        // be silently accepted, or `count` would be wrong.
        let mut set = BitSet::new(10);
        set.insert(63);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn remove_out_of_range_panics() {
        BitSet::new(10).remove(10);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn contains_out_of_range_panics() {
        BitSet::new(10).contains(10);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn zero_length_contains_panics() {
        BitSet::new(0).contains(0);
    }
}
