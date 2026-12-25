//! Byte-processing helpers used by the file-sync daemon.
//!
//! All functions here are on the daemon's hot path. They are written in
//! entirely safe Rust, structured so that LLVM can auto-vectorize the inner
//! loops (fixed-width lanes over `chunks_exact`, no per-byte branches or
//! modulo operations). Each is checked against a straightforward reference
//! implementation in the test module.

const MOD_ADLER: u32 = 65_521;

/// Largest `n` such that `255 * n * (n + 1) / 2 + (n + 1) * (MOD_ADLER - 1)`
/// fits in a `u32`; the scalar Adler-32 loop may run this many bytes between
/// reductions (the same constant zlib uses).
const ADLER_NMAX: usize = 5552;

/// Bytes processed per block in the vectorized Adler-32 loop.
const ADLER_LANES: usize = 64;

/// Blocks processed between reductions in the vectorized Adler-32 loop.
///
/// Must not exceed 5803 regardless of [`ADLER_LANES`]; see below.
///
/// The per-lane accumulator `acc` grows to at most
/// `255 * BLOCKS * (BLOCKS - 1) / 2`, which must fit in a `u32`:
/// `255 * 4096 * 4095 / 2 = 2_138_603_520 < u32::MAX`.
const ADLER_BLOCKS: usize = 4096;

/// Adler-32 checksum of `data`.
///
/// # Examples
///
/// ```
/// assert_eq!(bytehot::adler32(b"Wikipedia"), 0x11E6_0398);
/// assert_eq!(bytehot::adler32(b""), 1);
/// ```
#[must_use]
pub fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;

    let mut chunks = data.chunks_exact(ADLER_LANES * ADLER_BLOCKS);
    for chunk in &mut chunks {
        (a, b) = adler32_blocks(a, b, chunk);
    }
    let rest = chunks.remainder();
    let split = rest.len() - rest.len() % ADLER_LANES;
    let (blocks, tail) = rest.split_at(split);
    if !blocks.is_empty() {
        (a, b) = adler32_blocks(a, b, blocks);
    }
    (a, b) = adler32_scalar(a, b, tail);

    (b << 16) | a
}

/// Advances the Adler-32 state over `data`, whose length must be a multiple
/// of [`ADLER_LANES`] and at most `ADLER_LANES * ADLER_BLOCKS`.
///
/// For a block `x[0..L]` the update is
/// `a' = a + Σ x[i]` and `b' = b + L·a + Σ (L - i)·x[i]`.
/// Over `m` blocks the `L·a` terms sum to `L·(m·a₀ + Σ_j prefix_j)` where
/// `prefix_j` is the byte sum of all blocks before `j`. We track that with
/// two lane vectors: `sum[i]` (running byte sum of lane `i`) and `acc[i]`
/// (running sum of `sum[i]` taken before each block is added), which keeps
/// the inner loop a pair of independent lane-wise adds.
#[inline]
fn adler32_blocks(a: u32, b: u32, data: &[u8]) -> (u32, u32) {
    debug_assert!(data.len().is_multiple_of(ADLER_LANES));
    debug_assert!(data.len() <= ADLER_LANES * ADLER_BLOCKS);

    let mut sum = [0u32; ADLER_LANES];
    let mut acc = [0u32; ADLER_LANES];
    for block in data.chunks_exact(ADLER_LANES) {
        for i in 0..ADLER_LANES {
            acc[i] += sum[i];
            sum[i] += u32::from(block[i]);
        }
    }

    let m = (data.len() / ADLER_LANES) as u64;
    let lanes = ADLER_LANES as u64;
    let mut byte_sum: u64 = 0;
    let mut weighted: u64 = 0;
    let mut acc_sum: u64 = 0;
    for i in 0..ADLER_LANES {
        byte_sum += u64::from(sum[i]);
        weighted += (lanes - i as u64) * u64::from(sum[i]);
        acc_sum += u64::from(acc[i]);
    }

    // Bounds: acc_sum < ADLER_LANES * 2^31 and m <= ADLER_BLOCKS, so every
    // term below stays many orders of magnitude below 2^64.
    let modulus = u64::from(MOD_ADLER);
    let new_a = (u64::from(a) + byte_sum) % modulus;
    let new_b = (u64::from(b) + lanes * m * u64::from(a) + lanes * acc_sum + weighted) % modulus;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "both values were just reduced modulo MOD_ADLER, so they fit in a u32"
    )]
    (new_a as u32, new_b as u32)
}

/// Advances the Adler-32 state over `data` one byte at a time, reducing only
/// once every [`ADLER_NMAX`] bytes.
#[inline]
fn adler32_scalar(mut a: u32, mut b: u32, data: &[u8]) -> (u32, u32) {
    for chunk in data.chunks(ADLER_NMAX) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= MOD_ADLER;
        b %= MOD_ADLER;
    }
    (a, b)
}

/// Bytes compared per step in [`count_byte`]; one byte-wide counter per lane.
const COUNT_LANES: usize = 64;

/// Steps between flushing the `u8` lane counters, so they cannot overflow.
const COUNT_FLUSH: usize = 255;

/// Number of times `needle` occurs in `haystack`.
///
/// # Examples
///
/// ```
/// assert_eq!(bytehot::count_byte(b"hello world", b'o'), 2);
/// ```
#[must_use]
pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
    let mut count = 0usize;

    let mut chunks = haystack.chunks_exact(COUNT_LANES * COUNT_FLUSH);
    for chunk in &mut chunks {
        count += count_lanes(chunk, needle);
    }
    let rest = chunks.remainder();
    let split = rest.len() - rest.len() % COUNT_LANES;
    let (blocks, tail) = rest.split_at(split);
    count += count_lanes(blocks, needle);

    // Fewer than COUNT_LANES bytes remain; a plain loop is fine here.
    #[expect(
        clippy::naive_bytecount,
        reason = "short tail, and no new dependencies are allowed"
    )]
    let tail_count = tail.iter().filter(|&&byte| byte == needle).count();
    count + tail_count
}

/// Counts `needle` in `data`, whose length must be a multiple of
/// [`COUNT_LANES`] and at most `COUNT_LANES * COUNT_FLUSH`, using `u8` lane
/// counters (which vectorize to full-width byte compares and subtracts).
#[inline]
fn count_lanes(data: &[u8], needle: u8) -> usize {
    debug_assert!(data.len().is_multiple_of(COUNT_LANES));
    debug_assert!(data.len() <= COUNT_LANES * COUNT_FLUSH);

    let mut lanes = [0u8; COUNT_LANES];
    for block in data.chunks_exact(COUNT_LANES) {
        for i in 0..COUNT_LANES {
            lanes[i] += u8::from(block[i] == needle);
        }
    }
    lanes.iter().map(|&n| usize::from(n)).sum()
}

/// Bytes compared per step in [`first_mismatch`].
const MISMATCH_BLOCK: usize = 32;

/// Index of the first position where `a` and `b` differ, comparing up to the shorter length.
/// If one is a prefix of the other and the lengths differ, returns the shorter length.
/// Returns `None` if they are equal.
///
/// # Examples
///
/// ```
/// assert_eq!(bytehot::first_mismatch(b"abcd", b"abXd"), Some(2));
/// assert_eq!(bytehot::first_mismatch(b"abc", b"abcd"), Some(3));
/// assert_eq!(bytehot::first_mismatch(b"abc", b"abc"), None);
/// ```
#[must_use]
pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    let (head_a, head_b) = (&a[..n], &b[..n]);

    // Compare whole blocks (one vector compare each) and only scan
    // byte-by-byte inside the first block that differs.
    let mut offset = 0;
    for (block_a, block_b) in head_a
        .chunks_exact(MISMATCH_BLOCK)
        .zip(head_b.chunks_exact(MISMATCH_BLOCK))
    {
        if block_a != block_b {
            return Some(offset + mismatch_in(block_a, block_b));
        }
        offset += MISMATCH_BLOCK;
    }

    let (tail_a, tail_b) = (&head_a[offset..], &head_b[offset..]);
    if tail_a != tail_b {
        return Some(offset + mismatch_in(tail_a, tail_b));
    }
    if a.len() == b.len() { None } else { Some(n) }
}

/// Position of the first differing byte in two equal-length slices that are
/// known to differ somewhere.
#[inline]
fn mismatch_in(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).position(|(x, y)| x != y).unwrap_or(a.len())
}

// Compile-time guard for the overflow bound documented on `ADLER_BLOCKS`.
const _: () =
    assert!(255 * (ADLER_BLOCKS as u64) * (ADLER_BLOCKS as u64 - 1) / 2 <= u32::MAX as u64);

#[cfg(test)]
mod tests {
    use super::*;

    // Original byte-at-a-time implementations, kept verbatim as oracles.

    fn adler32_ref(data: &[u8]) -> u32 {
        let mut a: u32 = 1;
        let mut b: u32 = 0;
        for &byte in data {
            a = (a + u32::from(byte)) % MOD_ADLER;
            b = (b + a) % MOD_ADLER;
        }
        (b << 16) | a
    }

    #[expect(
        clippy::needless_range_loop,
        reason = "kept verbatim from the original implementation"
    )]
    fn count_byte_ref(haystack: &[u8], needle: u8) -> usize {
        let mut count = 0;
        for i in 0..haystack.len() {
            if haystack[i] == needle {
                count += 1;
            }
        }
        count
    }

    fn first_mismatch_ref(a: &[u8], b: &[u8]) -> Option<usize> {
        let n = a.len().min(b.len());
        for i in 0..n {
            if a[i] != b[i] {
                return Some(i);
            }
        }
        if a.len() == b.len() { None } else { Some(n) }
    }

    /// Small deterministic xorshift PRNG so tests need no dependencies.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, n: usize) -> usize {
            usize::try_from(self.next() % n as u64).expect("value is below n, which is a usize")
        }

        fn byte(&mut self) -> u8 {
            self.next().to_le_bytes()[0]
        }

        fn bytes(&mut self, len: usize) -> Vec<u8> {
            (0..len).map(|_| self.byte()).collect()
        }
    }

    /// Lengths around every internal block/chunk boundary, plus small ones.
    fn interesting_lengths() -> Vec<usize> {
        let mut lens: Vec<usize> = (0..=300).collect();
        for base in [
            ADLER_LANES,
            ADLER_LANES * ADLER_BLOCKS,
            2 * ADLER_LANES * ADLER_BLOCKS,
            ADLER_NMAX,
            COUNT_LANES,
            COUNT_LANES * COUNT_FLUSH,
            3 * COUNT_LANES * COUNT_FLUSH,
            MISMATCH_BLOCK,
        ] {
            for delta in [-33isize, -1, 0, 1, 31, 65] {
                if let Some(len) = base.checked_add_signed(delta) {
                    lens.push(len);
                }
            }
        }
        lens
    }

    #[test]
    fn adler32_known_values() {
        assert_eq!(adler32(b""), 1);
        assert_eq!(adler32(b"a"), 0x0062_0062);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn adler32_matches_reference_random() {
        let mut rng = Rng(0x1234_5678_9ABC_DEF1);
        for len in interesting_lengths() {
            let data = rng.bytes(len);
            assert_eq!(adler32(&data), adler32_ref(&data), "len={len}");
        }
    }

    #[test]
    fn adler32_matches_reference_extreme_bytes() {
        // All-0xFF input maximizes every accumulator and exercises the
        // overflow bounds; all-zero input keeps `a` at 1 throughout.
        for byte in [0x00, 0x01, 0xFF] {
            for len in interesting_lengths() {
                let data = vec![byte; len];
                assert_eq!(
                    adler32(&data),
                    adler32_ref(&data),
                    "byte={byte:#x} len={len}"
                );
            }
        }
        let big = vec![0xFF; 5 * ADLER_LANES * ADLER_BLOCKS + 777];
        assert_eq!(adler32(&big), adler32_ref(&big));
    }

    #[test]
    fn adler32_matches_reference_unaligned_slices() {
        let mut rng = Rng(42);
        let data = rng.bytes(3 * ADLER_LANES * ADLER_BLOCKS);
        for _ in 0..50 {
            let start = rng.below(data.len());
            let end = start + rng.below(data.len() - start + 1);
            let slice = &data[start..end];
            assert_eq!(adler32(slice), adler32_ref(slice), "range={start}..{end}");
        }
    }

    #[test]
    fn count_byte_matches_reference() {
        let mut rng = Rng(0xDEAD_BEEF);
        for len in interesting_lengths() {
            let data = rng.bytes(len);
            for needle in [0x00, 0x7F, 0xFF, data.first().copied().unwrap_or(1)] {
                assert_eq!(
                    count_byte(&data, needle),
                    count_byte_ref(&data, needle),
                    "len={len} needle={needle:#x}",
                );
            }
        }
    }

    #[test]
    fn count_byte_all_matching_does_not_overflow_lanes() {
        // Every byte matches, so each u8 lane counter hits exactly 255
        // before being flushed.
        for len in interesting_lengths() {
            let data = vec![b'x'; len];
            assert_eq!(count_byte(&data, b'x'), len, "len={len}");
            assert_eq!(count_byte(&data, b'y'), 0, "len={len}");
        }
    }

    #[test]
    fn count_byte_low_entropy_input() {
        let mut rng = Rng(7);
        let data: Vec<u8> = (0..200_003).map(|_| rng.byte() % 3).collect();
        for needle in 0..=3 {
            assert_eq!(count_byte(&data, needle), count_byte_ref(&data, needle));
        }
    }

    #[test]
    fn first_mismatch_matches_reference_at_every_position() {
        let mut rng = Rng(99);
        let base = rng.bytes(3 * MISMATCH_BLOCK + 7);
        // A difference at every possible index, for several lengths.
        for len in [0, 1, MISMATCH_BLOCK - 1, MISMATCH_BLOCK, base.len()] {
            let a = &base[..len];
            assert_eq!(first_mismatch(a, a), first_mismatch_ref(a, a));
            for i in 0..len {
                let mut b = a.to_vec();
                b[i] ^= 1 << rng.below(8);
                assert_eq!(first_mismatch(a, &b), Some(i));
                assert_eq!(first_mismatch(a, &b), first_mismatch_ref(a, &b));
            }
        }
    }

    #[test]
    fn first_mismatch_matches_reference_prefixes_and_random() {
        let mut rng = Rng(0x00C0_FFEE);
        for len in interesting_lengths() {
            let a = rng.bytes(len);
            // Equal, and each a strict prefix of the other.
            for cut in [0, len / 2, len.saturating_sub(1), len] {
                let b = &a[..cut];
                assert_eq!(
                    first_mismatch(&a, b),
                    first_mismatch_ref(&a, b),
                    "len={len} cut={cut}"
                );
                assert_eq!(
                    first_mismatch(b, &a),
                    first_mismatch_ref(b, &a),
                    "len={len} cut={cut}"
                );
            }
            // Random second slice of a random length, sharing a random prefix.
            let b_len = rng.below(len + 2);
            let mut b = rng.bytes(b_len);
            let shared = rng.below(len.min(b.len()) + 1);
            b[..shared].copy_from_slice(&a[..shared]);
            assert_eq!(
                first_mismatch(&a, &b),
                first_mismatch_ref(&a, &b),
                "len={len}"
            );
            assert_eq!(
                first_mismatch(&b, &a),
                first_mismatch_ref(&b, &a),
                "len={len}"
            );
        }
    }
}
