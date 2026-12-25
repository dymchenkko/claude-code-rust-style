//! A fixed-size bit set.
//!
//! [`BitSet`] stores a fixed number of bits packed into machine words. It is
//! intended for tracking membership over a small, dense index space, such as
//! which of `N` worker slots are currently busy.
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

/// A set of bits with a fixed length, fixed at construction.
///
/// Valid indices are `0..len`. Passing an index outside that range to any
/// method is a programming error and panics.
///
/// Bits are stored compactly, `64` per word.
#[derive(Clone, PartialEq, Eq, Hash, Default)]
pub struct BitSet {
    /// Packed bits. Bits at positions `>= len` in the last word are always zero,
    /// which keeps `count`, `Eq` and `Hash` correct without masking.
    words: Vec<Word>,
    len: usize,
}

impl BitSet {
    /// Creates a set of `len` bits, all clear.
    ///
    /// ```
    /// # use bitset::BitSet;
    /// let set = BitSet::new(100);
    /// assert_eq!(set.len(), 100);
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
    /// Returns `true` if the bit was previously clear, `false` if it was already set.
    ///
    /// # Panics
    ///
    /// Panics if `i >= self.len()`.
    pub fn insert(&mut self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        let slot = &mut self.words[word];
        let was_clear = *slot & mask == 0;
        *slot |= mask;
        was_clear
    }

    /// Clears bit `i`.
    ///
    /// Returns `true` if the bit was previously set, `false` if it was already clear.
    ///
    /// # Panics
    ///
    /// Panics if `i >= self.len()`.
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
    #[must_use]
    pub fn contains(&self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        self.words[word] & mask != 0
    }

    /// Returns the number of set bits.
    #[must_use]
    pub fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// Returns the number of bits in the set (set or clear), as passed to [`BitSet::new`].
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the set has a length of zero.
    ///
    /// This is about capacity, not contents; use `count() == 0` to test for no set bits.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns an iterator over the indices of set bits, in ascending order.
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.words.iter().enumerate().flat_map(|(wi, &w)| {
            let mut rest = w;
            std::iter::from_fn(move || {
                if rest == 0 {
                    return None;
                }
                let bit = rest.trailing_zeros() as usize;
                rest &= rest - 1;
                Some(wi * WORD_BITS + bit)
            })
        })
    }

    /// Maps `i` to its word index and bit mask, panicking if out of range.
    fn locate(&self, i: usize) -> (usize, Word) {
        assert!(
            i < self.len,
            "bit index out of range: the len is {} but the index is {i}",
            self.len
        );
        (i / WORD_BITS, 1 << (i % WORD_BITS))
    }
}

#[expect(clippy::missing_fields_in_debug, reason = "`words` is shown decoded as `set`")]
impl fmt::Debug for BitSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BitSet")
            .field("len", &self.len)
            .field("set", &DebugIndices(self))
            .finish()
    }
}

struct DebugIndices<'a>(&'a BitSet);

impl fmt::Debug for DebugIndices<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.0.iter()).finish()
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
            assert_eq!(set.is_empty(), len == 0);
            assert!((0..len).all(|i| !set.contains(i)));
        }
    }

    #[test]
    fn insert_remove_contains() {
        let mut set = BitSet::new(10);
        assert!(set.insert(3));
        assert!(!set.insert(3), "second insert reports already set");
        assert!(set.contains(3));
        assert!(!set.contains(2));
        assert!(!set.contains(4));
        assert_eq!(set.count(), 1);

        assert!(set.remove(3));
        assert!(!set.remove(3), "second remove reports already clear");
        assert!(!set.contains(3));
        assert_eq!(set.count(), 0);
    }

    #[test]
    fn word_boundaries() {
        let len = 130;
        let mut set = BitSet::new(len);
        let edges = [0, 63, 64, 127, 128, 129];
        for &i in &edges {
            assert!(set.insert(i));
        }
        assert_eq!(set.count(), edges.len());
        for i in 0..len {
            assert_eq!(set.contains(i), edges.contains(&i), "bit {i}");
        }
        assert_eq!(set.iter().collect::<Vec<_>>(), edges);
    }

    #[test]
    fn fill_and_drain() {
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
    fn equality_ignores_history() {
        let mut a = BitSet::new(70);
        let b = BitSet::new(70);
        a.insert(69);
        a.remove(69);
        assert_eq!(a, b);
        assert_ne!(BitSet::new(70), BitSet::new(71));
    }

    #[test]
    fn debug_lists_set_bits() {
        let mut set = BitSet::new(70);
        set.insert(1);
        set.insert(65);
        assert_eq!(format!("{set:?}"), "BitSet { len: 70, set: {1, 65} }");
    }

    #[test]
    #[should_panic(expected = "bit index out of range")]
    fn insert_out_of_range_panics() {
        // Index 10 lies inside the backing word, so this checks `len`, not storage.
        BitSet::new(10).insert(10);
    }

    #[test]
    #[should_panic(expected = "bit index out of range")]
    fn remove_out_of_range_panics() {
        BitSet::new(10).remove(10);
    }

    #[test]
    #[should_panic(expected = "bit index out of range")]
    fn contains_out_of_range_panics() {
        let _ = BitSet::new(10).contains(10);
    }

    #[test]
    #[should_panic(expected = "bit index out of range")]
    fn empty_set_panics() {
        let _ = BitSet::new(0).contains(0);
    }
}
