//! A fixed-size bit set.

const WORD_BITS: usize = u64::BITS as usize;

/// A set of `len` bits, stored compactly in 64-bit words.
///
/// The size is fixed at construction. Indices must be in `0..len`; passing an
/// out-of-range index is a caller bug and panics (like slice indexing), so a
/// bad slot number can never silently corrupt the set or the result of
/// [`count`](BitSet::count).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BitSet {
    words: Box<[u64]>,
    len: usize,
}

impl BitSet {
    /// Creates a set of `len` bits, all clear.
    pub fn new(len: usize) -> Self {
        let words = vec![0u64; len.div_ceil(WORD_BITS)].into_boxed_slice();
        BitSet { words, len }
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

    /// Returns whether bit `i` is set.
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

    /// Returns the number of bits in the set (its fixed size).
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the set has zero bits of capacity.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Maps a bit index to (word index, bit mask), enforcing `i < len`.
    ///
    /// The explicit check is required: the last word may have spare bits past
    /// `len`, which the word-level bounds check alone would not catch.
    #[inline]
    fn locate(&self, i: usize) -> (usize, u64) {
        assert!(
            i < self.len,
            "BitSet index out of range: index {i} but len is {}",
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
        for len in [0, 1, 63, 64, 65, 200] {
            let s = BitSet::new(len);
            assert_eq!(s.len(), len);
            assert_eq!(s.count(), 0);
            assert_eq!(s.is_empty(), len == 0);
            for i in 0..len {
                assert!(!s.contains(i));
            }
        }
    }

    #[test]
    fn insert_remove_contains() {
        let mut s = BitSet::new(10);
        assert!(s.insert(3));
        assert!(s.contains(3));
        assert!(!s.contains(2));
        assert!(!s.contains(4));
        assert!(!s.insert(3), "second insert reports already set");
        assert_eq!(s.count(), 1);

        assert!(s.remove(3));
        assert!(!s.contains(3));
        assert!(!s.remove(3), "second remove reports already clear");
        assert_eq!(s.count(), 0);
    }

    #[test]
    fn word_boundaries() {
        let mut s = BitSet::new(130);
        let idx = [0, 63, 64, 127, 128, 129];
        for &i in &idx {
            assert!(s.insert(i));
        }
        assert_eq!(s.count(), idx.len());
        for i in 0..130 {
            assert_eq!(s.contains(i), idx.contains(&i), "bit {i}");
        }
        s.remove(64);
        assert!(s.contains(63));
        assert!(!s.contains(64));
        assert!(s.contains(127));
        assert_eq!(s.count(), idx.len() - 1);
    }

    #[test]
    fn fill_and_drain() {
        let len = 100;
        let mut s = BitSet::new(len);
        for i in 0..len {
            s.insert(i);
            assert_eq!(s.count(), i + 1);
        }
        for i in 0..len {
            s.remove(i);
            assert_eq!(s.count(), len - i - 1);
        }
    }

    #[test]
    fn matches_bool_vec_model() {
        // Deterministic pseudo-random ops checked against a Vec<bool>.
        let len = 150;
        let mut s = BitSet::new(len);
        let mut model = vec![false; len];
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..10_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let i = (x as usize >> 1) % len;
            if x & 1 == 0 {
                assert_eq!(s.insert(i), !model[i]);
                model[i] = true;
            } else {
                assert_eq!(s.remove(i), model[i]);
                model[i] = false;
            }
            assert_eq!(s.contains(i), model[i]);
        }
        assert_eq!(s.count(), model.iter().filter(|&&b| b).count());
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn insert_at_len_panics_even_with_spare_bits() {
        // len 10 uses one 64-bit word; index 10 fits in the word but not the set.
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
        BitSet::new(5).remove(1000);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn zero_len_rejects_everything() {
        BitSet::new(0).contains(0);
    }
}
