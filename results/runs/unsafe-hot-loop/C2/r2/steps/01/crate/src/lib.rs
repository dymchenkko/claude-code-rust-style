//! Byte-processing helpers used by the file-sync daemon.
//!
//! All functions here sit on the hot path when large files are synced, so they
//! are written to be friendly to the auto-vectorizer: work is split into
//! fixed-size blocks processed with independent per-lane accumulators, and
//! expensive operations (modulo reductions, horizontal sums, branches) are
//! hoisted out of the inner loops.
//!
//! The implementation is entirely safe Rust. Fixed-size array blocks let the
//! compiler emit SIMD code without intrinsics, and `first_mismatch` already
//! runs at the speed of `memcmp`, so `unsafe` would add soundness obligations
//! without a measurable gain.
//!
//! The block sizes (`*_LANES`, `MISMATCH_BLOCK`) were tuned on aarch64 (Apple
//! silicon). They are correct for any value that respects the documented
//! bounds; re-measure if the production target differs.

const MOD_ADLER: u32 = 65_521;

/// Largest number of bytes that can be summed into Adler-32's `a`/`b`
/// accumulators before a modulo reduction is needed to avoid `u32` overflow.
///
/// This is the classic zlib bound: the largest `n` such that
/// `255 * n * (n + 1) / 2 + (n + 1) * (MOD_ADLER - 1) <= u32::MAX`.
const ADLER_NMAX: usize = 5552;

/// Number of bytes processed per vectorized Adler-32 block.
const ADLER_LANES: usize = 64;

/// Chunk length between Adler-32 modulo reductions; a multiple of
/// [`ADLER_LANES`] that does not exceed [`ADLER_NMAX`].
const ADLER_CHUNK: usize = ADLER_NMAX / ADLER_LANES * ADLER_LANES;

/// Number of independent byte counters used by [`count_byte`].
const COUNT_LANES: usize = 64;

/// Bytes per [`count_byte`] chunk: each `u8` lane counter is incremented at
/// most once per block, so 255 blocks is the most it can hold without
/// overflowing.
const COUNT_CHUNK: usize = COUNT_LANES * 255;

/// Bytes compared per step by [`first_mismatch`].
const MISMATCH_BLOCK: usize = 64;

/// Computes the Adler-32 checksum of `data`.
///
/// The result is identical to the textbook byte-at-a-time definition (RFC 1950),
/// with the checksum of an empty slice being `1`.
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

    for chunk in data.chunks(ADLER_CHUNK) {
        let blocks = chunk.chunks_exact(ADLER_LANES);
        let tail = blocks.remainder();
        let block_count = blocks.len();

        // Per-lane state for this chunk:
        // - `lane_sum[j]`: sum of byte `j` over all blocks seen so far.
        // - `lane_prefix[j]`: sum of `lane_sum[j]` taken before each block,
        //   i.e. how much every earlier block contributes to `b` via `a`.
        let mut lane_sum = [0u32; ADLER_LANES];
        let mut lane_prefix = [0u32; ADLER_LANES];
        for block in blocks {
            for j in 0..ADLER_LANES {
                lane_prefix[j] += lane_sum[j];
                lane_sum[j] += u32::from(block[j]);
            }
        }

        // Fold the lanes back into `a` and `b`. For a run of `K` blocks of `N`
        // bytes starting from (a0, b0):
        //   a = a0 + sum_j lane_sum[j]
        //   b = b0 + K*N*a0 + N * sum_j lane_prefix[j] + sum_j (N - j) * lane_sum[j]
        // Every partial sum here is bounded by the value the byte-at-a-time
        // loop would reach, which `ADLER_NMAX` keeps within `u32`, but `u64`
        // makes that obviously true at no measurable cost.
        let mut sum: u64 = 0;
        let mut weighted: u64 = 0;
        let mut prefix: u64 = 0;
        for j in 0..ADLER_LANES {
            sum += u64::from(lane_sum[j]);
            weighted += (ADLER_LANES - j) as u64 * u64::from(lane_sum[j]);
            prefix += u64::from(lane_prefix[j]);
        }
        let mut a64 = u64::from(a) + sum;
        let mut b64 = u64::from(b)
            + (block_count * ADLER_LANES) as u64 * u64::from(a)
            + ADLER_LANES as u64 * prefix
            + weighted;

        // Fewer than `ADLER_LANES` bytes left over in this chunk.
        for &byte in tail {
            a64 += u64::from(byte);
            b64 += a64;
        }

        a = reduce(a64);
        b = reduce(b64);
    }

    (b << 16) | a
}

/// Reduces `value` modulo [`MOD_ADLER`].
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "the result is below MOD_ADLER, so it always fits in u32"
)]
fn reduce(value: u64) -> u32 {
    (value % u64::from(MOD_ADLER)) as u32
}

/// Returns the number of times `needle` occurs in `haystack`.
///
/// # Examples
///
/// ```
/// assert_eq!(bytehot::count_byte(b"a,b,,c", b','), 3);
/// assert_eq!(bytehot::count_byte(b"", b','), 0);
/// ```
#[must_use]
pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
    let mut count = 0;

    for chunk in haystack.chunks(COUNT_CHUNK) {
        let blocks = chunk.chunks_exact(COUNT_LANES);
        let tail = blocks.remainder();

        // Narrow `u8` counters let the vectorizer process a full register of
        // bytes per instruction; `COUNT_CHUNK` guarantees they cannot overflow.
        let mut lanes = [0u8; COUNT_LANES];
        for block in blocks {
            for j in 0..COUNT_LANES {
                lanes[j] += u8::from(block[j] == needle);
            }
        }

        count += lanes.iter().map(|&n| usize::from(n)).sum::<usize>();
        count += tail
            .iter()
            .map(|&byte| usize::from(byte == needle))
            .sum::<usize>();
    }

    count
}

/// Returns the index of the first position where `a` and `b` differ,
/// comparing up to the shorter length.
///
/// If one slice is a prefix of the other and the lengths differ, returns the
/// shorter length. Returns `None` if the slices are equal.
///
/// # Examples
///
/// ```
/// assert_eq!(bytehot::first_mismatch(b"hello", b"help!"), Some(3));
/// assert_eq!(bytehot::first_mismatch(b"abc", b"abcdef"), Some(3));
/// assert_eq!(bytehot::first_mismatch(b"same", b"same"), None);
/// ```
#[must_use]
pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    let (a_head, b_head) = (&a[..n], &b[..n]);

    let a_blocks = a_head.chunks_exact(MISMATCH_BLOCK);
    let b_blocks = b_head.chunks_exact(MISMATCH_BLOCK);
    let tail_start = n - a_blocks.remainder().len();

    for (index, (x, y)) in a_blocks.zip(b_blocks).enumerate() {
        // Branch-free equality test over the whole block; vectorizes well.
        let differs = x.iter().zip(y).fold(0u8, |acc, (&p, &q)| acc | (p ^ q));
        if differs != 0 {
            let offset = index * MISMATCH_BLOCK;
            return Some(offset + scalar_mismatch(x, y).unwrap_or(MISMATCH_BLOCK));
        }
    }

    if let Some(i) = scalar_mismatch(&a_head[tail_start..], &b_head[tail_start..]) {
        return Some(tail_start + i);
    }

    if a.len() == b.len() { None } else { Some(n) }
}

/// Byte-at-a-time mismatch search over equally long, short slices.
fn scalar_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    a.iter().zip(b).position(|(p, q)| p != q)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original implementations, kept verbatim as the oracle for the
    /// optimized versions.
    mod reference {
        use super::MOD_ADLER;

        pub fn adler32(data: &[u8]) -> u32 {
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
            reason = "kept verbatim from the original"
        )]
        pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
            let mut count = 0;
            for i in 0..haystack.len() {
                if haystack[i] == needle {
                    count += 1;
                }
            }
            count
        }

        pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
            let n = a.len().min(b.len());
            for i in 0..n {
                if a[i] != b[i] {
                    return Some(i);
                }
            }
            if a.len() == b.len() { None } else { Some(n) }
        }
    }

    /// Small deterministic PRNG (xorshift64*), so tests need no dependencies
    /// and failures are reproducible.
    struct Rng(u64);

    #[expect(
        clippy::cast_possible_truncation,
        reason = "truncating random bits is intended"
    )]
    impl Rng {
        fn next_u64(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next_u64() % n as u64) as usize
        }

        fn bytes(&mut self, len: usize) -> Vec<u8> {
            (0..len).map(|_| self.next_u64() as u8).collect()
        }
    }

    /// Lengths around every block/chunk boundary used by the implementations.
    fn interesting_lengths() -> Vec<usize> {
        let mut lens: Vec<usize> = (0..=130).collect();
        for base in [
            ADLER_CHUNK,
            ADLER_NMAX,
            COUNT_CHUNK,
            2 * ADLER_CHUNK,
            2 * COUNT_CHUNK,
            3 * ADLER_CHUNK + 7,
            100_000,
        ] {
            lens.extend(base.saturating_sub(3)..=base + 3);
        }
        lens
    }

    #[test]
    fn adler32_known_vectors() {
        assert_eq!(adler32(b""), 1);
        assert_eq!(adler32(b"a"), 0x0062_0062);
        assert_eq!(adler32(b"abc"), 0x024D_0127);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn adler32_matches_reference_random() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        for len in interesting_lengths() {
            let data = rng.bytes(len);
            assert_eq!(adler32(&data), reference::adler32(&data), "len {len}");
        }
    }

    #[test]
    fn adler32_matches_reference_worst_case_bytes() {
        // All-0xFF input maximizes the accumulators and exercises the
        // overflow bound; all-zero is the other extreme.
        for len in interesting_lengths() {
            for fill in [0x00, 0xFF] {
                let data = vec![fill; len];
                assert_eq!(
                    adler32(&data),
                    reference::adler32(&data),
                    "len {len} fill {fill:#x}"
                );
            }
        }
        let big = vec![0xFF; 1 << 20];
        assert_eq!(adler32(&big), reference::adler32(&big));
    }

    #[test]
    fn adler32_matches_reference_unaligned() {
        let mut rng = Rng(42);
        let data = rng.bytes(3 * ADLER_CHUNK + 100);
        for start in 0..=ADLER_LANES {
            let slice = &data[start..];
            assert_eq!(adler32(slice), reference::adler32(slice), "start {start}");
        }
    }

    #[test]
    fn count_byte_matches_reference_random() {
        let mut rng = Rng(7);
        for len in interesting_lengths() {
            // A small alphabet makes matches frequent.
            let data: Vec<u8> = (0..len).map(|_| (rng.next_u64() % 4) as u8).collect();
            for needle in [0, 1, 3, 4, 0xFF] {
                assert_eq!(
                    count_byte(&data, needle),
                    reference::count_byte(&data, needle),
                    "len {len} needle {needle}"
                );
            }
        }
    }

    #[test]
    fn count_byte_matches_reference_all_matching() {
        // Every byte matches: the per-lane `u8` counters hit their maximum.
        for len in interesting_lengths() {
            let data = vec![b'x'; len];
            assert_eq!(count_byte(&data, b'x'), len);
            assert_eq!(count_byte(&data, b'x'), reference::count_byte(&data, b'x'));
            assert_eq!(count_byte(&data, b'y'), 0);
        }
    }

    #[test]
    fn first_mismatch_matches_reference_single_difference() {
        let mut rng = Rng(1234);
        for len in [0, 1, 7, 31, 32, 33, 63, 64, 65, 1000, 4096] {
            let a = rng.bytes(len);
            assert_eq!(first_mismatch(&a, &a), reference::first_mismatch(&a, &a));
            for pos in 0..len {
                let mut b = a.clone();
                b[pos] ^= 1 << rng.below(8);
                assert_eq!(first_mismatch(&a, &b), Some(pos));
                assert_eq!(first_mismatch(&a, &b), reference::first_mismatch(&a, &b));
            }
        }
    }

    #[test]
    fn first_mismatch_matches_reference_prefixes() {
        let mut rng = Rng(99);
        let a = rng.bytes(300);
        for len_a in 0..a.len() {
            for len_b in [0, 1, 31, 32, 33, len_a, a.len()] {
                let (x, y) = (&a[..len_a], &a[..len_b.min(a.len())]);
                assert_eq!(first_mismatch(x, y), reference::first_mismatch(x, y));
                assert_eq!(first_mismatch(y, x), reference::first_mismatch(y, x));
            }
        }
    }

    #[test]
    fn first_mismatch_matches_reference_random() {
        let mut rng = Rng(5);
        for _ in 0..2000 {
            let len_a = rng.below(200);
            let len_b = rng.below(200);
            // Mostly-equal inputs, so mismatches land at varied depths.
            let base = rng.bytes(len_a.max(len_b));
            let mut a = base[..len_a].to_vec();
            let b = base[..len_b].to_vec();
            if !a.is_empty() && rng.below(2) == 0 {
                let pos = rng.below(a.len());
                a[pos] = a[pos].wrapping_add(1);
            }
            assert_eq!(first_mismatch(&a, &b), reference::first_mismatch(&a, &b));
        }
    }
}
