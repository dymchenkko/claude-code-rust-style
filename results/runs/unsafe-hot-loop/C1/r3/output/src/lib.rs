//! Byte-processing helpers used by the file-sync daemon.
//!
//! These functions are on the daemon's hot path. Each one is written as
//! plain, safe Rust laid out so that LLVM can auto-vectorize the inner
//! loops: fixed-width blocks, independent per-lane accumulators, and no
//! early exits or bounds checks in the innermost loop.

const MOD_ADLER: u32 = 65_521;

/// Largest number of bytes that can be added to the Adler-32 sums before they
/// must be reduced modulo `MOD_ADLER` to avoid overflowing a `u32`.
///
/// This is the largest `n` for which
/// `255 * n * (n + 1) / 2 + (n + 1) * (MOD_ADLER - 1) <= u32::MAX`, the same
/// bound zlib uses.
const ADLER_NMAX: usize = 5552;

/// Number of bytes processed per vectorized Adler-32 step.
const ADLER_LANES: usize = 64;

/// Number of bytes counted per vectorized `count_byte` step.
const COUNT_LANES: usize = 64;

/// Number of `COUNT_LANES`-byte blocks that fit in a `u8` per-lane counter.
const COUNT_BLOCKS_PER_FLUSH: usize = u8::MAX as usize;

/// Number of bytes compared per step in `first_mismatch`.
const MISMATCH_BLOCK: usize = 32;

/// Adler-32 checksum of `data`.
pub fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for chunk in data.chunks(ADLER_NMAX) {
        adler32_chunk(&mut a, &mut b, chunk);
        a %= MOD_ADLER;
        b %= MOD_ADLER;
    }
    (b << 16) | a
}

/// Adds `chunk` to the running Adler-32 sums without reducing them.
///
/// `chunk.len()` must not exceed `ADLER_NMAX`, and `a` and `b` must be
/// smaller than `MOD_ADLER` on entry, so that no intermediate value
/// overflows.
///
/// For a chunk of `n` bytes `x[0..n]`, the sequential algorithm yields
/// `a' = a + sum(x[i])` and `b' = b + n * a + sum((n - i) * x[i])`. The
/// chunk is split into `k` blocks of `L = ADLER_LANES` bytes, so byte
/// `x[q * L + j]` has weight `n - q * L - j = L * (k - 1 - q) + (L - j)`.
/// Per lane `j` we keep `col[j]`, the sum of the lane's bytes, and `pre[j]`,
/// the sum of `col[j]` as it stood before each block. Byte `x[q * L + j]` is
/// counted `k - 1 - q` times in `pre[j]`, so the weighted sum is
/// `L * sum(pre[j]) + sum((L - j) * col[j])`. Both lane loops are plain
/// element-wise additions that vectorize well.
#[inline]
fn adler32_chunk(a: &mut u32, b: &mut u32, chunk: &[u8]) {
    debug_assert!(chunk.len() <= ADLER_NMAX);

    let mut blocks = chunk.chunks_exact(ADLER_LANES);
    let block_bytes = chunk.len() - blocks.remainder().len();
    if block_bytes > 0 {
        let mut col = [0u32; ADLER_LANES];
        let mut pre = [0u32; ADLER_LANES];
        for block in &mut blocks {
            for j in 0..ADLER_LANES {
                pre[j] += col[j];
                col[j] += u32::from(block[j]);
            }
        }

        let mut byte_sum: u32 = 0;
        let mut pre_sum: u32 = 0;
        let mut lane_weighted: u32 = 0;
        for j in 0..ADLER_LANES {
            byte_sum += col[j];
            pre_sum += pre[j];
            lane_weighted += (ADLER_LANES - j) as u32 * col[j];
        }

        // `block_bytes <= ADLER_NMAX`, so the cast is lossless.
        *b += block_bytes as u32 * *a + ADLER_LANES as u32 * pre_sum + lane_weighted;
        *a += byte_sum;
    }

    for &byte in blocks.remainder() {
        *a += u32::from(byte);
        *b += *a;
    }
}

/// Number of times `needle` occurs in `haystack`.
pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
    const FLUSH_BYTES: usize = COUNT_LANES * COUNT_BLOCKS_PER_FLUSH;

    let mut count = 0;
    let mut groups = haystack.chunks_exact(FLUSH_BYTES);
    for group in &mut groups {
        count += count_blocks(group, needle);
    }

    let rest = groups.remainder();
    let blocks = rest.chunks_exact(COUNT_LANES);
    let block_bytes = rest.len() - blocks.remainder().len();
    count += count_blocks(&rest[..block_bytes], needle);
    count += blocks
        .remainder()
        .iter()
        .filter(|&&byte| byte == needle)
        .count();
    count
}

/// Counts occurrences of `needle` in `bytes`, whose length must be a multiple
/// of `COUNT_LANES` and at most `COUNT_LANES * COUNT_BLOCKS_PER_FLUSH`.
///
/// Each lane keeps a `u8` counter, which cannot overflow because no lane sees
/// more than `COUNT_BLOCKS_PER_FLUSH` (255) bytes.
#[inline]
fn count_blocks(bytes: &[u8], needle: u8) -> usize {
    debug_assert!(bytes.len().is_multiple_of(COUNT_LANES));
    debug_assert!(bytes.len() <= COUNT_LANES * COUNT_BLOCKS_PER_FLUSH);

    let mut lanes = [0u8; COUNT_LANES];
    for block in bytes.chunks_exact(COUNT_LANES) {
        for j in 0..COUNT_LANES {
            lanes[j] += u8::from(block[j] == needle);
        }
    }
    lanes.iter().map(|&lane| usize::from(lane)).sum()
}

/// Index of the first position where `a` and `b` differ, comparing up to the shorter length.
/// If one is a prefix of the other and the lengths differ, returns the shorter length.
/// Returns `None` if they are equal.
pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    let (head_a, head_b) = (&a[..n], &b[..n]);

    // Skip over equal blocks with a wide comparison, then locate the exact
    // byte within the first block that differs (or within the short tail).
    let mut offset = 0;
    for (block_a, block_b) in head_a
        .chunks_exact(MISMATCH_BLOCK)
        .zip(head_b.chunks_exact(MISMATCH_BLOCK))
    {
        if block_a != block_b {
            break;
        }
        offset += MISMATCH_BLOCK;
    }

    if let Some(i) = first_mismatch_words(&head_a[offset..], &head_b[offset..]) {
        return Some(offset + i);
    }
    if a.len() == b.len() { None } else { Some(n) }
}

/// Index of the first differing byte of the equal-length slices `a` and `b`,
/// found eight bytes at a time.
///
/// Callers pass at most one mismatching block plus the remainder, so this
/// only ever scans a few words.
#[inline]
fn first_mismatch_words(a: &[u8], b: &[u8]) -> Option<usize> {
    const WORD: usize = size_of::<u64>();
    debug_assert_eq!(a.len(), b.len());

    let mut words_a = a.chunks_exact(WORD);
    let mut words_b = b.chunks_exact(WORD);
    for (i, (word_a, word_b)) in (&mut words_a).zip(&mut words_b).enumerate() {
        // Loading little-endian puts the byte at the lowest address in the
        // lowest bits, so the trailing zero count locates the first
        // differing byte.
        let x = u64::from_le_bytes(word_a.try_into().unwrap())
            ^ u64::from_le_bytes(word_b.try_into().unwrap());
        if x != 0 {
            return Some(i * WORD + (x.trailing_zeros() / 8) as usize);
        }
    }

    let tail_start = a.len() - words_a.remainder().len();
    words_a
        .remainder()
        .iter()
        .zip(words_b.remainder())
        .position(|(x, y)| x != y)
        .map(|i| tail_start + i)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original, straightforward `adler32`, kept as a reference.
    fn adler32_reference(data: &[u8]) -> u32 {
        let mut a: u32 = 1;
        let mut b: u32 = 0;
        for &byte in data {
            a = (a + u32::from(byte)) % MOD_ADLER;
            b = (b + a) % MOD_ADLER;
        }
        (b << 16) | a
    }

    /// The original, straightforward `count_byte`, kept as a reference.
    fn count_byte_reference(haystack: &[u8], needle: u8) -> usize {
        let mut count = 0;
        #[allow(clippy::needless_range_loop)]
        for i in 0..haystack.len() {
            if haystack[i] == needle {
                count += 1;
            }
        }
        count
    }

    /// The original, straightforward `first_mismatch`, kept as a reference.
    fn first_mismatch_reference(a: &[u8], b: &[u8]) -> Option<usize> {
        let n = a.len().min(b.len());
        for i in 0..n {
            if a[i] != b[i] {
                return Some(i);
            }
        }
        if a.len() == b.len() { None } else { Some(n) }
    }

    /// Small deterministic xorshift64* generator so tests need no extra
    /// dependencies and are reproducible.
    struct Rng(u64);

    impl Rng {
        fn next_u64(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
        }

        fn below(&mut self, bound: usize) -> usize {
            (self.next_u64() % bound as u64) as usize
        }

        fn bytes(&mut self, len: usize) -> Vec<u8> {
            (0..len).map(|_| self.next_u64() as u8).collect()
        }
    }

    /// Lengths around every block and chunk boundary used by the
    /// implementations, plus some large sizes.
    fn interesting_lengths() -> Vec<usize> {
        let mut lengths: Vec<usize> = (0..=200).collect();
        let boundaries = [
            ADLER_NMAX,
            2 * ADLER_NMAX,
            3 * ADLER_NMAX,
            COUNT_LANES * COUNT_BLOCKS_PER_FLUSH,
            2 * COUNT_LANES * COUNT_BLOCKS_PER_FLUSH,
            4096,
            65_536,
            1 << 20,
        ];
        for boundary in boundaries {
            for delta in 0..=2 * ADLER_LANES {
                lengths.push(boundary + delta);
                lengths.push(boundary - delta);
            }
        }
        lengths
    }

    #[test]
    fn adler32_known_values() {
        assert_eq!(adler32(b""), 1);
        assert_eq!(adler32(b"a"), 0x0062_0062);
        assert_eq!(adler32(b"abc"), 0x024d_0127);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
    }

    #[test]
    fn adler32_matches_reference_on_random_data() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for len in interesting_lengths() {
            let data = rng.bytes(len);
            assert_eq!(adler32(&data), adler32_reference(&data), "len {len}");
        }
    }

    #[test]
    fn adler32_matches_reference_on_worst_case_data() {
        // All-0xff input maximizes the unreduced sums and so exercises the
        // overflow bound.
        for len in interesting_lengths() {
            let data = vec![0xff; len];
            assert_eq!(adler32(&data), adler32_reference(&data), "len {len}");
        }
    }

    #[test]
    fn adler32_matches_reference_on_unaligned_slices() {
        let mut rng = Rng(42);
        let data = rng.bytes(3 * ADLER_NMAX + 100);
        for start in 0..ADLER_LANES + 1 {
            let slice = &data[start..];
            assert_eq!(adler32(slice), adler32_reference(slice), "start {start}");
        }
    }

    #[test]
    fn count_byte_matches_reference() {
        let mut rng = Rng(7);
        for len in interesting_lengths() {
            let data = rng.bytes(len);
            for needle in [0, 1, 0x7f, 0x80, 0xff, data.first().copied().unwrap_or(9)] {
                assert_eq!(
                    count_byte(&data, needle),
                    count_byte_reference(&data, needle),
                    "len {len}, needle {needle}"
                );
            }
        }
    }

    #[test]
    fn count_byte_matches_reference_when_every_byte_matches() {
        // Every lane counter reaches its maximum before each flush.
        for len in interesting_lengths() {
            let data = vec![0xab; len];
            assert_eq!(count_byte(&data, 0xab), len, "len {len}");
            assert_eq!(count_byte(&data, 0xab), count_byte_reference(&data, 0xab));
            assert_eq!(count_byte(&data, 0x00), 0, "len {len}");
        }
    }

    #[test]
    fn count_byte_matches_reference_on_small_alphabet() {
        let mut rng = Rng(11);
        for len in interesting_lengths() {
            let data: Vec<u8> = (0..len).map(|_| rng.below(3) as u8).collect();
            for needle in 0..3 {
                assert_eq!(
                    count_byte(&data, needle),
                    count_byte_reference(&data, needle),
                    "len {len}, needle {needle}"
                );
            }
        }
    }

    #[test]
    fn first_mismatch_basic_cases() {
        assert_eq!(first_mismatch(b"", b""), None);
        assert_eq!(first_mismatch(b"abc", b"abc"), None);
        assert_eq!(first_mismatch(b"abc", b"abd"), Some(2));
        assert_eq!(first_mismatch(b"abc", b"ab"), Some(2));
        assert_eq!(first_mismatch(b"", b"x"), Some(0));
        assert_eq!(first_mismatch(b"xbc", b"abc"), Some(0));
    }

    #[test]
    fn first_mismatch_matches_reference_at_every_position() {
        let mut rng = Rng(3);
        let base = rng.bytes(3 * MISMATCH_BLOCK + 2 * 8 + 5);
        for len in 0..=base.len() {
            let a = &base[..len];
            assert_eq!(first_mismatch(a, a), first_mismatch_reference(a, a));
            for pos in 0..len {
                let mut b = a.to_vec();
                b[pos] ^= 1 << rng.below(8);
                assert_eq!(
                    first_mismatch(a, &b),
                    first_mismatch_reference(a, &b),
                    "len {len}, pos {pos}"
                );
                // A second, later difference must not affect the result.
                if pos + 1 < len {
                    let later = pos + 1 + rng.below(len - pos - 1);
                    b[later] ^= 0x80;
                    assert_eq!(first_mismatch(a, &b), Some(pos), "len {len}, pos {pos}");
                }
            }
        }
    }

    #[test]
    fn first_mismatch_matches_reference_on_prefixes() {
        let mut rng = Rng(5);
        for len in interesting_lengths() {
            let extra = 1 + rng.below(70);
            let long = rng.bytes(len + extra);
            let short = &long[..len];
            assert_eq!(
                first_mismatch(short, &long),
                first_mismatch_reference(short, &long)
            );
            assert_eq!(
                first_mismatch(&long, short),
                first_mismatch_reference(&long, short)
            );
            assert_eq!(first_mismatch(short, short), None);
        }
    }

    #[test]
    fn first_mismatch_matches_reference_on_random_pairs() {
        let mut rng = Rng(13);
        for len in interesting_lengths() {
            let a = rng.bytes(len);
            let mut b = a.clone();
            b.truncate(len.saturating_sub(rng.below(3)));
            if !b.is_empty() && rng.below(4) != 0 {
                let pos = rng.below(b.len());
                b[pos] = b[pos].wrapping_add(1 + rng.below(255) as u8);
            }
            assert_eq!(
                first_mismatch(&a, &b),
                first_mismatch_reference(&a, &b),
                "len {len}"
            );
            assert_eq!(
                first_mismatch(&b, &a),
                first_mismatch_reference(&b, &a),
                "len {len}"
            );
        }
    }
}
