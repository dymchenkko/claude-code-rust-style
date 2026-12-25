//! A fixed-size bit set.
//!
//! [`BitSet`] stores a fixed number of bits, packed into 64-bit words. Its
//! size is chosen at construction and never changes. Bits are addressed by
//! index in `0..len`; addressing a bit outside that range is a programming
//! error and panics.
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
//!
//! assert!(busy.remove(3));
//! assert_eq!(busy.count(), 0);
//! assert_eq!(busy.len(), 8);
//! ```

/// Storage word for the bits.
type Word = u64;

/// Number of bits held by one [`Word`].
const WORD_BITS: usize = Word::BITS as usize;

/// A set of `len` bits, stored compactly in 64-bit words.
///
/// Bits beyond `len` in the last word are always kept clear, so equality,
/// hashing and [`count`](Self::count) only reflect bits inside the set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct BitSet {
    words: Box<[Word]>,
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
    /// let set = BitSet::new(100);
    /// assert_eq!(set.len(), 100);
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
        let was_clear = self.words[word] & mask == 0;
        self.words[word] |= mask;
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
    /// set.insert(1);
    /// assert!(set.remove(1));
    /// assert!(!set.remove(1));
    /// ```
    pub fn remove(&mut self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        let was_set = self.words[word] & mask != 0;
        self.words[word] &= !mask;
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
    /// assert!(!set.contains(1));
    /// ```
    #[must_use]
    pub fn contains(&self, i: usize) -> bool {
        let (word, mask) = self.locate(i);
        self.words[word] & mask != 0
    }

    /// Returns the number of set bits.
    ///
    /// This scans the backing words, so it runs in `O(len / 64)`.
    #[must_use]
    pub fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// Returns the number of bits in the set, set or clear.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the set holds zero bits.
    ///
    /// This is about capacity, not contents; see [`count`](Self::count)
    /// for the number of set bits.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Maps bit `i` to its word index and in-word mask, checking bounds.
    fn locate(&self, i: usize) -> (usize, Word) {
        assert!(
            i < self.len,
            "bit index out of range: index is {i} but len is {}",
            self.len
        );
        (i / WORD_BITS, 1 << (i % WORD_BITS))
    }
}
