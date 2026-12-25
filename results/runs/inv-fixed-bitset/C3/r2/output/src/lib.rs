//! A fixed-size bit set.
//!
//! [`BitSet`] holds a fixed number of bits, chosen at construction, packed
//! into 64-bit words. It suits tracking membership over a dense, bounded range
//! of indices, such as which of `N` worker slots are currently busy.
//!
//! The size never changes after construction. Every index passed to the set
//! must lie in `0..len`; passing an index outside that range is a programming
//! error and panics.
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

/// Number of bits stored in each backing word.
const WORD_BITS: usize = u64::BITS as usize;

/// A set of `len` bits, each either set or clear, stored compactly in words.
///
/// Bits beyond `len` in the last word are always kept clear, so whole-word
/// operations such as [`count`](Self::count) need no masking.
///
/// # Examples
///
/// ```
/// use bitset::BitSet;
///
/// let mut slots = BitSet::new(100);
/// assert!(slots.insert(42));
/// assert!(!slots.insert(42)); // already set
/// assert!(slots.remove(42));
/// assert!(slots.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct BitSet {
    words: Box<[u64]>,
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
            words: vec![0; len.div_ceil(WORD_BITS)].into_boxed_slice(),
            len,
        }
    }

    /// Sets bit `i`, returning `true` if it was previously clear.
    ///
    /// # Panics
    ///
    /// Panics if `i >= self.len()`.
    pub fn insert(&mut self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        let was_clear = *word & mask == 0;
        *word |= mask;
        was_clear
    }

    /// Clears bit `i`, returning `true` if it was previously set.
    ///
    /// # Panics
    ///
    /// Panics if `i >= self.len()`.
    pub fn remove(&mut self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        let was_set = *word & mask != 0;
        *word &= !mask;
        was_set
    }

    /// Returns `true` if bit `i` is set.
    ///
    /// # Panics
    ///
    /// Panics if `i >= self.len()`.
    #[must_use]
    pub fn contains(&self, i: usize) -> bool {
        self.check_index(i);
        self.words[i / WORD_BITS] & bit_mask(i) != 0
    }

    /// Returns the number of set bits.
    #[must_use]
    pub fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// Returns the total number of bits, set or clear.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if no bits are set.
    ///
    /// Note this differs from `len() == 0`: a set with capacity for bits is
    /// empty as long as none of them are set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|&w| w == 0)
    }

    /// Validates `i` and returns its word together with the bit mask within it.
    fn locate(&mut self, i: usize) -> (&mut u64, u64) {
        self.check_index(i);
        (&mut self.words[i / WORD_BITS], bit_mask(i))
    }

    /// Panics if `i` is outside `0..len`.
    ///
    /// Without this check, indices in the unused tail of the last word would
    /// be silently accepted and corrupt [`count`](Self::count).
    fn check_index(&self, i: usize) {
        assert!(
            i < self.len,
            "bit index out of range: index is {i} but len is {}",
            self.len
        );
    }
}

/// Returns the mask selecting bit `i` within its word.
fn bit_mask(i: usize) -> u64 {
    1 << (i % WORD_BITS)
}
