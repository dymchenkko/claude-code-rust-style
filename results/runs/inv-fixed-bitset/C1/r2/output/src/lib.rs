//! A fixed-size bit set.

const WORD_BITS: usize = u64::BITS as usize;

/// A set of bits with a fixed size chosen at construction time.
///
/// Bits are stored compactly in 64-bit words. Valid indices are `0..len`.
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
    ///
    /// Panics if `i >= self.len()`.
    pub fn insert(&mut self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        let was_clear = self.words[word] & mask == 0;
        self.words[word] |= mask;
        was_clear
    }

    /// Clears bit `i`. Returns `true` if the bit was previously set.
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
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// Returns the total number of bits in the set.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the set has a size of zero bits.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the word index and bit mask for bit `i`.
    ///
    /// The bounds check is required even though the trailing word may have
    /// room for `i`: setting a padding bit would corrupt `count()`.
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
        let set = BitSet::new(130);
        assert_eq!(set.len(), 130);
        assert_eq!(set.count(), 0);
        assert!((0..130).all(|i| !set.contains(i)));
    }

    #[test]
    fn zero_length_set() {
        let set = BitSet::new(0);
        assert_eq!(set.len(), 0);
        assert!(set.is_empty());
        assert_eq!(set.count(), 0);
    }

    #[test]
    fn insert_and_remove_report_changes() {
        let mut set = BitSet::new(10);
        assert!(set.insert(3));
        assert!(!set.insert(3));
        assert!(set.contains(3));
        assert_eq!(set.count(), 1);

        assert!(set.remove(3));
        assert!(!set.remove(3));
        assert!(!set.contains(3));
        assert_eq!(set.count(), 0);
    }

    #[test]
    fn bits_are_independent_across_word_boundaries() {
        let mut set = BitSet::new(200);
        let indices = [0, 1, 63, 64, 65, 127, 128, 199];
        for &i in &indices {
            set.insert(i);
        }
        assert_eq!(set.count(), indices.len());
        for i in 0..200 {
            assert_eq!(set.contains(i), indices.contains(&i), "bit {i}");
        }

        set.remove(64);
        assert!(set.contains(63));
        assert!(!set.contains(64));
        assert!(set.contains(65));
        assert_eq!(set.count(), indices.len() - 1);
    }

    #[test]
    fn fill_every_bit() {
        for len in [1, 63, 64, 65, 128, 129] {
            let mut set = BitSet::new(len);
            for i in 0..len {
                set.insert(i);
            }
            assert_eq!(set.count(), len, "len {len}");
        }
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn insert_out_of_range_panics() {
        // Index 10 fits in the backing word but is past `len`.
        BitSet::new(10).insert(10);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn remove_out_of_range_panics() {
        BitSet::new(64).remove(64);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn contains_out_of_range_panics() {
        BitSet::new(0).contains(0);
    }
}
