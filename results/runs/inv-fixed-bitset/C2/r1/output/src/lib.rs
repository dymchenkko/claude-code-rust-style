//! A fixed-size bit set.
//!
//! [`BitSet`] stores a fixed number of bits packed into machine words. It is
//! intended for tracking membership over a dense, known-in-advance index range,
//! such as which of `N` worker slots are currently busy.
//!
//! # Examples
//!
//! ```
//! use bitset::BitSet;
//!
//! let mut busy = BitSet::new(8);
//! busy.insert(3);
//! busy.insert(5);
//! assert!(busy.contains(3));
//! assert_eq!(busy.count(), 2);
//!
//! busy.remove(3);
//! assert!(!busy.contains(3));
//! assert_eq!(busy.count(), 1);
//! ```

use std::fmt;

type Word = u64;
const WORD_BITS: usize = Word::BITS as usize;

/// A set of bits with a fixed length, stored compactly in words.
///
/// Valid indices are `0..len`. Passing an index outside that range to any
/// method is a programming error and panics.
///
/// # Examples
///
/// ```
/// use bitset::BitSet;
///
/// let mut set = BitSet::new(100);
/// assert!(set.insert(42));
/// assert!(!set.insert(42)); // already set
/// assert!(set.contains(42));
/// assert!(set.remove(42));
/// assert!(set.is_empty());
/// ```
#[derive(Clone, PartialEq, Eq, Hash, Default)]
pub struct BitSet {
    // Invariant: `words.len() == len.div_ceil(WORD_BITS)`, and every bit at a
    // position `>= len` in the last word is zero. `count` relies on this.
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

    /// Sets bit `i`, returning `true` if it was previously clear.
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
    /// assert!(set.insert(1));
    /// assert!(!set.insert(1));
    /// ```
    pub fn insert(&mut self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        let slot = &mut self.words[word];
        let was_clear = *slot & mask == 0;
        *slot |= mask;
        was_clear
    }

    /// Clears bit `i`, returning `true` if it was previously set.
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
    /// set.insert(2);
    /// assert!(set.remove(2));
    /// assert!(!set.remove(2));
    /// ```
    pub fn remove(&mut self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        let slot = &mut self.words[word];
        let was_set = *slot & mask != 0;
        *slot &= !mask;
        was_set
    }

    /// Returns whether bit `i` is set.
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
    /// # Examples
    ///
    /// ```
    /// use bitset::BitSet;
    ///
    /// let mut set = BitSet::new(200);
    /// set.insert(0);
    /// set.insert(199);
    /// assert_eq!(set.count(), 2);
    /// ```
    #[must_use]
    pub fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// Returns the total number of bits in the set.
    ///
    /// # Examples
    ///
    /// ```
    /// use bitset::BitSet;
    ///
    /// assert_eq!(BitSet::new(7).len(), 7);
    /// ```
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if no bits are set.
    ///
    /// Note this is about set bits, not [`len`](Self::len): a set of non-zero
    /// length with every bit clear is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use bitset::BitSet;
    ///
    /// let mut set = BitSet::new(3);
    /// assert!(set.is_empty());
    /// set.insert(1);
    /// assert!(!set.is_empty());
    /// ```
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|&w| w == 0)
    }

    /// Maps a bit index to its word index and in-word mask.
    ///
    /// Panics if `i` is out of range. The check is required, not just
    /// defensive: indices in the last word's padding would otherwise pass the
    /// slice bounds check and silently corrupt `count`.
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
    reason = "raw words are shown decoded as the `ones` index set"
)]
impl fmt::Debug for BitSet {
    /// Formats as the length plus the list of set indices.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        struct Ones<'a>(&'a BitSet);
        impl fmt::Debug for Ones<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_set()
                    .entries((0..self.0.len).filter(|&i| self.0.contains(i)))
                    .finish()
            }
        }
        f.debug_struct("BitSet")
            .field("len", &self.len)
            .field("ones", &Ones(self))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_is_all_clear() {
        let set = BitSet::new(130);
        assert_eq!(set.len(), 130);
        assert_eq!(set.count(), 0);
        assert!(set.is_empty());
        assert!((0..130).all(|i| !set.contains(i)));
    }

    #[test]
    fn storage_is_compact() {
        assert_eq!(BitSet::new(0).words.len(), 0);
        assert_eq!(BitSet::new(1).words.len(), 1);
        assert_eq!(BitSet::new(64).words.len(), 1);
        assert_eq!(BitSet::new(65).words.len(), 2);
    }

    #[test]
    fn zero_length() {
        let set = BitSet::new(0);
        assert_eq!(set.len(), 0);
        assert_eq!(set.count(), 0);
        assert!(set.is_empty());
    }

    #[test]
    fn insert_remove_return_values() {
        let mut set = BitSet::new(10);
        assert!(set.insert(4));
        assert!(!set.insert(4));
        assert!(set.remove(4));
        assert!(!set.remove(4));
    }

    #[test]
    fn bits_are_independent_across_word_boundaries() {
        let mut set = BitSet::new(200);
        for i in [0, 63, 64, 127, 128, 199] {
            set.insert(i);
        }
        assert_eq!(set.count(), 6);
        for i in 0..200 {
            assert_eq!(
                set.contains(i),
                [0, 63, 64, 127, 128, 199].contains(&i),
                "bit {i}"
            );
        }
        set.remove(64);
        assert!(set.contains(63));
        assert!(!set.contains(64));
        assert_eq!(set.count(), 5);
    }

    #[test]
    fn fill_and_drain() {
        let mut set = BitSet::new(100);
        (0..100).for_each(|i| _ = set.insert(i));
        assert_eq!(set.count(), 100);
        (0..100).for_each(|i| _ = set.remove(i));
        assert_eq!(set.count(), 0);
        assert!(set.is_empty());
    }

    #[test]
    #[should_panic(expected = "bit index out of range")]
    fn insert_out_of_range_panics() {
        BitSet::new(10).insert(10);
    }

    #[test]
    #[should_panic(expected = "bit index out of range")]
    fn insert_into_padding_panics() {
        // Index 63 lies inside the first word's storage but outside `len`;
        // it must not be accepted, or `count` would report a phantom bit.
        let mut set = BitSet::new(10);
        set.insert(63);
    }

    #[test]
    #[should_panic(expected = "bit index out of range")]
    fn remove_out_of_range_panics() {
        BitSet::new(10).remove(10);
    }

    #[test]
    #[should_panic(expected = "bit index out of range")]
    fn contains_out_of_range_panics() {
        _ = BitSet::new(0).contains(0);
    }

    #[test]
    fn equality_and_clone() {
        let mut a = BitSet::new(70);
        a.insert(69);
        let b = a.clone();
        assert_eq!(a, b);
        a.remove(69);
        assert_ne!(a, b);
        assert_ne!(BitSet::new(3), BitSet::new(4));
    }

    #[test]
    fn debug_lists_set_bits() {
        let mut set = BitSet::new(5);
        set.insert(1);
        set.insert(4);
        assert_eq!(format!("{set:?}"), "BitSet { len: 5, ones: {1, 4} }");
    }
}
