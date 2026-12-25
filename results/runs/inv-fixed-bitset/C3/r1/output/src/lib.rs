//! A fixed-size bit set.
//!
//! [`BitSet`] holds a fixed number of bits, chosen at construction, packed
//! into 64-bit words. Its size never changes after creation; bits are
//! addressed by index in `0..len`.
//!
//! Indices outside that range are a contract violation, so every
//! index-taking method panics on them instead of returning an error.
//!
//! # Examples
//!
//! ```
//! use bitset::BitSet;
//!
//! let mut busy = BitSet::new(8);
//! busy.insert(3);
//! busy.insert(5);
//!
//! assert!(busy.contains(3));
//! assert!(!busy.contains(4));
//! assert_eq!(busy.count(), 2);
//! assert_eq!(busy.len(), 8);
//! ```

/// Number of bits stored per backing word.
const WORD_BITS: usize = u64::BITS as usize;

/// A set of a fixed number of bits, stored compactly in 64-bit words.
///
/// All bits start clear. The size is fixed at construction via
/// [`BitSet::new`] and cannot change afterwards.
///
/// # Examples
///
/// ```
/// use bitset::BitSet;
///
/// let mut slots = BitSet::new(100);
/// assert!(slots.insert(42));   // newly set
/// assert!(!slots.insert(42));  // already set
/// assert!(slots.remove(42));   // was set, now clear
/// assert_eq!(slots.count(), 0);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct BitSet {
    /// Backing storage. Bits at positions `>= len` in the last word are
    /// always zero, so `count` and equality only see real bits.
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
    #[track_caller]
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
    #[track_caller]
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
    #[track_caller]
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

    /// Returns the total number of bits in the set, set or clear.
    ///
    /// # Examples
    ///
    /// ```
    /// use bitset::BitSet;
    ///
    /// assert_eq!(BitSet::new(65).len(), 65);
    /// ```
    #[expect(
        clippy::len_without_is_empty,
        reason = "`is_empty` would be ambiguous between zero size and zero set bits"
    )]
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Maps bit index `i` to its word index and bit mask.
    #[track_caller]
    fn locate(&self, i: usize) -> (usize, u64) {
        assert!(
            i < self.len,
            "bit index out of range: index is {i} but len is {}",
            self.len
        );
        (i / WORD_BITS, 1 << (i % WORD_BITS))
    }
}
