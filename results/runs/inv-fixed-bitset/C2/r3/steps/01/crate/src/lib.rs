//! A fixed-size bit set.
//!
//! [`BitSet`] stores a fixed number of bits packed into machine words. It is
//! intended for tracking membership over a small, dense, known-in-advance
//! index space, such as which of `N` worker slots are currently busy.
//!
//! # Examples
//!
//! ```
//! use bitset::BitSet;
//!
//! let mut busy = BitSet::new(8);
//! assert!(busy.insert(3));
//! assert!(busy.contains(3));
//! assert_eq!(busy.count(), 1);
//! assert!(busy.remove(3));
//! assert_eq!(busy.count(), 0);
//! ```

use std::fmt;

type Word = u64;
const WORD_BITS: usize = Word::BITS as usize;

/// A set of bits with a fixed length, stored compactly in 64-bit words.
///
/// The length is chosen at construction and never changes. Valid indices are
/// `0..len`; passing an index outside that range to [`insert`](Self::insert),
/// [`remove`](Self::remove), or [`contains`](Self::contains) is a programming
/// error and panics.
///
/// # Examples
///
/// ```
/// use bitset::BitSet;
///
/// let mut set = BitSet::new(100);
/// set.insert(0);
/// set.insert(99);
/// assert_eq!(set.count(), 2);
/// assert_eq!(set.len(), 100);
/// ```
#[derive(Clone, PartialEq, Eq, Hash, Default)]
pub struct BitSet {
    /// Packed bits; bit `i` lives at `words[i / 64]`, position `i % 64`.
    ///
    /// Invariant: bits at positions `>= len` in the last word are always clear.
    words: Vec<Word>,
    len: usize,
}

impl BitSet {
    /// Creates a set of `len` bits, all clear.
    ///
    /// # Examples
    ///
    /// ```
    /// use bitset::BitSet;
    ///
    /// let set = BitSet::new(10);
    /// assert_eq!(set.len(), 10);
    /// assert_eq!(set.count(), 0);
    /// ```
    #[must_use]
    pub fn new(len: usize) -> Self {
        Self {
            words: vec![0; len.div_ceil(WORD_BITS)],
            len,
        }
    }

    /// Sets bit `i`.
    ///
    /// Returns `true` if the bit was previously clear, `false` if it was
    /// already set.
    ///
    /// # Panics
    ///
    /// Panics if `i >= self.len()`.
    ///
    /// # Examples
    ///
    /// ```
    /// use bitset::BitSet;
    ///
    /// let mut set = BitSet::new(4);
    /// assert!(set.insert(2));
    /// assert!(!set.insert(2));
    /// ```
    pub fn insert(&mut self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        let slot = &mut self.words[word];
        let was_clear = *slot & mask == 0;
        *slot |= mask;
        was_clear
    }

    /// Clears bit `i`.
    ///
    /// Returns `true` if the bit was previously set, `false` if it was
    /// already clear.
    ///
    /// # Panics
    ///
    /// Panics if `i >= self.len()`.
    ///
    /// # Examples
    ///
    /// ```
    /// use bitset::BitSet;
    ///
    /// let mut set = BitSet::new(4);
    /// set.insert(1);
    /// assert!(set.remove(1));
    /// assert!(!set.remove(1));
    /// ```
    pub fn remove(&mut self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        let slot = &mut self.words[word];
        let was_set = *slot & mask != 0;
        *slot &= !mask;
        was_set
    }

    /// Returns `true` if bit `i` is set.
    ///
    /// # Panics
    ///
    /// Panics if `i >= self.len()`.
    ///
    /// # Examples
    ///
    /// ```
    /// use bitset::BitSet;
    ///
    /// let mut set = BitSet::new(4);
    /// set.insert(0);
    /// assert!(set.contains(0));
    /// assert!(!set.contains(3));
    /// ```
    #[must_use]
    pub fn contains(&self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        self.words[word] & mask != 0
    }

    /// Returns the number of set bits.
    ///
    /// This runs in time proportional to `len / 64`.
    ///
    /// # Examples
    ///
    /// ```
    /// use bitset::BitSet;
    ///
    /// let mut set = BitSet::new(130);
    /// set.insert(0);
    /// set.insert(129);
    /// assert_eq!(set.count(), 2);
    /// ```
    #[must_use]
    pub fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// Returns the number of bits in the set, i.e. one past the largest valid
    /// index.
    ///
    /// # Examples
    ///
    /// ```
    /// use bitset::BitSet;
    ///
    /// assert_eq!(BitSet::new(65).len(), 65);
    /// ```
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the set has length zero (holds no bits at all).
    ///
    /// Note this is about capacity, not membership: a set with `len() > 0`
    /// and no bits set is *not* empty by this definition. Use
    /// `count() == 0` to check for no set bits.
    ///
    /// # Examples
    ///
    /// ```
    /// use bitset::BitSet;
    ///
    /// assert!(BitSet::new(0).is_empty());
    /// assert!(!BitSet::new(1).is_empty());
    /// ```
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Maps index `i` to its word index and bit mask, panicking if out of range.
    fn locate(&self, i: usize) -> (usize, Word) {
        assert!(
            i < self.len,
            "bit index out of range: the len is {} but the index is {i}",
            self.len
        );
        (i / WORD_BITS, 1 << (i % WORD_BITS))
    }
}

#[expect(
    clippy::missing_fields_in_debug,
    reason = "raw words are shown decoded as the list of set indices"
)]
impl fmt::Debug for BitSet {
    /// Formats as the length plus the list of set indices, e.g.
    /// `BitSet { len: 8, set: [1, 5] }`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let set: Vec<usize> = (0..self.len).filter(|&i| self.contains(i)).collect();
        f.debug_struct("BitSet")
            .field("len", &self.len)
            .field("set", &set)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_is_all_clear() {
        for len in [0, 1, 63, 64, 65, 200] {
            let set = BitSet::new(len);
            assert_eq!(set.len(), len);
            assert_eq!(set.count(), 0);
            assert!((0..len).all(|i| !set.contains(i)));
        }
    }

    #[test]
    fn storage_is_compact() {
        assert_eq!(BitSet::new(0).words.len(), 0);
        assert_eq!(BitSet::new(1).words.len(), 1);
        assert_eq!(BitSet::new(64).words.len(), 1);
        assert_eq!(BitSet::new(65).words.len(), 2);
    }

    #[test]
    fn insert_remove_contains_round_trip() {
        let mut set = BitSet::new(10);
        assert!(set.insert(4));
        assert!(set.contains(4));
        assert!(!set.insert(4), "second insert reports already set");
        assert_eq!(set.count(), 1);

        assert!(set.remove(4));
        assert!(!set.contains(4));
        assert!(!set.remove(4), "second remove reports already clear");
        assert_eq!(set.count(), 0);
    }

    #[test]
    fn bits_are_independent_across_word_boundaries() {
        let mut set = BitSet::new(130);
        for i in [0, 63, 64, 127, 128, 129] {
            set.insert(i);
        }
        assert_eq!(set.count(), 6);
        for i in 0..130 {
            let expected = matches!(i, 0 | 63 | 64 | 127 | 128 | 129);
            assert_eq!(set.contains(i), expected, "bit {i}");
        }
        set.remove(64);
        assert!(set.contains(63));
        assert!(!set.contains(64));
        assert_eq!(set.count(), 5);
    }

    #[test]
    fn fill_every_bit() {
        let len = 100;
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
    #[should_panic(expected = "bit index out of range: the len is 10 but the index is 10")]
    fn insert_out_of_range_panics() {
        BitSet::new(10).insert(10);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn insert_in_trailing_word_bits_panics() {
        // Index 70 fits inside the second storage word but is beyond len.
        BitSet::new(65).insert(70);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn remove_out_of_range_panics() {
        BitSet::new(3).remove(3);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn contains_out_of_range_panics() {
        let _ = BitSet::new(0).contains(0);
    }

    #[test]
    fn is_empty_reflects_len() {
        assert!(BitSet::new(0).is_empty());
        assert!(BitSet::default().is_empty());
        assert!(!BitSet::new(5).is_empty());
    }

    #[test]
    fn debug_lists_set_indices() {
        let mut set = BitSet::new(8);
        set.insert(1);
        set.insert(5);
        assert_eq!(format!("{set:?}"), "BitSet { len: 8, set: [1, 5] }");
    }

    #[test]
    fn equality_and_clone() {
        let mut a = BitSet::new(70);
        a.insert(66);
        let b = a.clone();
        assert_eq!(a, b);
        a.remove(66);
        assert_ne!(a, b);
    }
}
