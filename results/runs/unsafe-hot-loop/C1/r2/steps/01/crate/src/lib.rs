//! Byte-processing helpers used by the file-sync daemon.
//!
//! All three functions are on the daemon's hot path. They are written in
//! safe Rust, with loops shaped so that LLVM auto-vectorizes them (NEON on
//! aarch64, SSE2/AVX2 on x86-64). The `tests` module checks each one against
//! a straightforward byte-at-a-time reference implementation.

const MOD_ADLER: u32 = 65_521;

/// Bytes folded into the Adler-32 state between modular reductions. This is
/// the largest multiple of `ADLER_LANES` not exceeding zlib's `NMAX` (5552),
/// which keeps every lane accumulator in `adler32_chunk` far from `u32`
/// overflow.
const ADLER_NMAX: usize = 5_536;

/// Bytes processed per inner-loop step of `adler32`.
const ADLER_LANES: usize = 32;

/// Bytes processed per inner-loop step of `count_byte`.
const COUNT_LANES: usize = 32;

/// Number of `COUNT_LANES`-byte blocks that fit before a `u8` lane counter
/// could overflow.
const COUNT_BLOCKS_PER_FLUSH: usize = u8::MAX as usize;

/// Bytes compared per `memcmp` step of `first_mismatch`.
const MISMATCH_BLOCK: usize = 256;

/// Adler-32 checksum of `data`.
pub fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;

    let mut chunks = data.chunks_exact(ADLER_NMAX);
    for chunk in &mut chunks {
        (a, b) = adler32_chunk(a, b, chunk);
    }
    let rest = chunks.remainder();
    let (body, tail) = rest.split_at(rest.len() - rest.len() % ADLER_LANES);
    (a, b) = adler32_chunk(a, b, body);
    // Fewer than `ADLER_LANES` bytes remain, so `b` cannot overflow before
    // the final reduction.
    for &byte in tail {
        a += u32::from(byte);
        b += a;
    }
    (b % MOD_ADLER) << 16 | (a % MOD_ADLER)
}

/// Folds `chunk` into the running Adler-32 state `(a, b)`.
///
/// `chunk.len()` must be a multiple of `ADLER_LANES` and at most
/// `ADLER_NMAX`. The inputs must be fully reduced (`< MOD_ADLER`), and the
/// outputs are fully reduced.
///
/// For a chunk `x[0..n]`, the per-byte recurrence unrolls to
/// `a' = a + sum(x[i])` and `b' = b + n * a + sum((n - i) * x[i])`. Each
/// `ADLER_LANES`-byte block is accumulated lane-wise so the loop body is pure
/// vector arithmetic:
///
/// * `lane_a[j]` is the sum of byte `j` over the blocks seen so far.
/// * `lane_prefix[j]` is the sum of `lane_a[j]` taken at the start of every
///   block, which accounts for each byte's contribution to later blocks.
/// * `lane_weighted[j]` is the sum of `(ADLER_LANES - j) * x` within each
///   block.
#[inline]
fn adler32_chunk(a: u32, b: u32, chunk: &[u8]) -> (u32, u32) {
    debug_assert!(chunk.len().is_multiple_of(ADLER_LANES) && chunk.len() <= ADLER_NMAX);

    let mut lane_a = [0u32; ADLER_LANES];
    let mut lane_prefix = [0u32; ADLER_LANES];
    let mut lane_weighted = [0u32; ADLER_LANES];
    for block in chunk.chunks_exact(ADLER_LANES) {
        for j in 0..ADLER_LANES {
            let x = u32::from(block[j]);
            lane_prefix[j] += lane_a[j];
            lane_a[j] += x;
            lane_weighted[j] += (ADLER_LANES - j) as u32 * x;
        }
    }

    // Combine in `u64`: for a full chunk of 0xFF bytes the
    // `ADLER_LANES * sum_prefix` term alone exceeds `u32::MAX`.
    let sum_a: u64 = lane_a.iter().map(|&v| u64::from(v)).sum();
    let sum_prefix: u64 = lane_prefix.iter().map(|&v| u64::from(v)).sum();
    let sum_weighted: u64 = lane_weighted.iter().map(|&v| u64::from(v)).sum();
    let n = chunk.len() as u64;
    let modulus = u64::from(MOD_ADLER);

    let new_a = (u64::from(a) + sum_a) % modulus;
    let new_b = (u64::from(b) + n * u64::from(a) + ADLER_LANES as u64 * sum_prefix + sum_weighted)
        % modulus;
    (new_a as u32, new_b as u32)
}

/// Number of times `needle` occurs in `haystack`.
pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
    let mut count = 0;

    let mut blocks = haystack.chunks_exact(COUNT_LANES);
    // Count matches per lane in `u8` counters (the widest vector form), and
    // flush them to `count` before any lane can exceed 255.
    loop {
        let mut lanes = [0u8; COUNT_LANES];
        let mut processed = 0;
        for block in blocks.by_ref().take(COUNT_BLOCKS_PER_FLUSH) {
            for j in 0..COUNT_LANES {
                lanes[j] += u8::from(block[j] == needle);
            }
            processed += 1;
        }
        count += lanes.iter().map(|&v| usize::from(v)).sum::<usize>();
        if processed < COUNT_BLOCKS_PER_FLUSH {
            break;
        }
    }

    count
        + blocks
            .remainder()
            .iter()
            .filter(|&&byte| byte == needle)
            .count()
}

/// Index of the first position where `a` and `b` differ, comparing up to the shorter length.
/// If one is a prefix of the other and the lengths differ, returns the shorter length.
/// Returns `None` if they are equal.
pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    let (a_common, b_common) = (&a[..n], &b[..n]);

    // Skip equal blocks with the platform's optimized `memcmp`, then pinpoint
    // the mismatch within the first block that differs.
    let mut offset = 0;
    for (a_block, b_block) in a_common
        .chunks(MISMATCH_BLOCK)
        .zip(b_common.chunks(MISMATCH_BLOCK))
    {
        if a_block != b_block {
            return Some(offset + mismatch_in_block(a_block, b_block));
        }
        offset += a_block.len();
    }

    if a.len() == b.len() { None } else { Some(n) }
}

/// Index of the first differing byte of two equal-length slices that are
/// known to differ.
#[inline]
fn mismatch_in_block(a: &[u8], b: &[u8]) -> usize {
    const WORD: usize = size_of::<u64>();

    let mut a_words = a.chunks_exact(WORD);
    let mut b_words = b.chunks_exact(WORD);
    let mut offset = 0;
    for (a_word, b_word) in (&mut a_words).zip(&mut b_words) {
        // Little-endian loads put the lowest-addressed byte in the least
        // significant position, so `trailing_zeros` finds the first
        // differing byte.
        let a_word = u64::from_le_bytes(a_word.try_into().unwrap());
        let b_word = u64::from_le_bytes(b_word.try_into().unwrap());
        let diff = a_word ^ b_word;
        if diff != 0 {
            return offset + (diff.trailing_zeros() / 8) as usize;
        }
        offset += WORD;
    }

    offset
        + a_words
            .remainder()
            .iter()
            .zip(b_words.remainder())
            .position(|(x, y)| x != y)
            .expect("blocks are known to differ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original byte-at-a-time implementation of `adler32`.
    fn adler32_reference(data: &[u8]) -> u32 {
        let mut a: u32 = 1;
        let mut b: u32 = 0;
        for &byte in data {
            a = (a + u32::from(byte)) % MOD_ADLER;
            b = (b + a) % MOD_ADLER;
        }
        (b << 16) | a
    }

    /// The original byte-at-a-time implementation of `count_byte`.
    #[allow(clippy::needless_range_loop)]
    fn count_byte_reference(haystack: &[u8], needle: u8) -> usize {
        let mut count = 0;
        for i in 0..haystack.len() {
            if haystack[i] == needle {
                count += 1;
            }
        }
        count
    }

    /// The original byte-at-a-time implementation of `first_mismatch`.
    #[allow(clippy::needless_range_loop)]
    fn first_mismatch_reference(a: &[u8], b: &[u8]) -> Option<usize> {
        let n = a.len().min(b.len());
        for i in 0..n {
            if a[i] != b[i] {
                return Some(i);
            }
        }
        if a.len() == b.len() { None } else { Some(n) }
    }

    /// Deterministic xorshift64* byte generator, so tests need no
    /// dependencies and failures are reproducible.
    struct Rng(u64);

    impl Rng {
        fn next_u64(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        fn bytes(&mut self, len: usize) -> Vec<u8> {
            (0..len).map(|_| self.next_u64() as u8).collect()
        }

        /// Bytes drawn from a small alphabet, so matches are frequent.
        fn bytes_from(&mut self, len: usize, alphabet: &[u8]) -> Vec<u8> {
            (0..len)
                .map(|_| alphabet[(self.next_u64() % alphabet.len() as u64) as usize])
                .collect()
        }
    }

    /// Lengths around every internal block boundary, plus a few large ones.
    fn interesting_lengths() -> Vec<usize> {
        let mut lengths: Vec<usize> = (0..=600).collect();
        for boundary in [
            ADLER_NMAX,
            2 * ADLER_NMAX,
            COUNT_LANES * COUNT_BLOCKS_PER_FLUSH,
            2 * COUNT_LANES * COUNT_BLOCKS_PER_FLUSH,
            MISMATCH_BLOCK * 4,
        ] {
            lengths.extend(boundary.saturating_sub(40)..boundary + 40);
        }
        lengths.extend([65_536, 100_003, 1 << 20]);
        lengths
    }

    #[test]
    fn adler32_known_values() {
        assert_eq!(adler32(b""), 1);
        assert_eq!(adler32(b"a"), 0x0062_0062);
        assert_eq!(adler32(b"abc"), 0x024D_0127);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn adler32_matches_reference_on_random_data() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        for len in interesting_lengths() {
            let data = rng.bytes(len);
            assert_eq!(adler32(&data), adler32_reference(&data), "len {len}");
        }
    }

    #[test]
    fn adler32_matches_reference_on_extreme_data() {
        // All-0xFF input maximizes every accumulator, exercising the
        // overflow bounds; all-zero input keeps `a` at 1 throughout.
        for len in [ADLER_NMAX - 1, ADLER_NMAX, ADLER_NMAX + 1, 1 << 20] {
            for fill in [0x00, 0x01, 0xFE, 0xFF] {
                let data = vec![fill; len];
                assert_eq!(
                    adler32(&data),
                    adler32_reference(&data),
                    "len {len} fill {fill:#x}"
                );
            }
        }
    }

    #[test]
    fn adler32_matches_reference_on_unaligned_slices() {
        let data = Rng(7).bytes(3 * ADLER_NMAX);
        for start in 0..ADLER_LANES + 1 {
            let slice = &data[start..];
            assert_eq!(adler32(slice), adler32_reference(slice), "start {start}");
        }
    }

    #[test]
    fn count_byte_matches_reference_on_random_data() {
        let mut rng = Rng(0xD1B5_4A32_D192_ED03);
        for len in interesting_lengths() {
            let data = rng.bytes_from(len, b"\n\0ab");
            for needle in [b'\n', 0, b'a', b'z'] {
                assert_eq!(
                    count_byte(&data, needle),
                    count_byte_reference(&data, needle),
                    "len {len} needle {needle:#x}"
                );
            }
        }
    }

    #[test]
    fn count_byte_handles_every_byte_matching() {
        // Every lane counter hits its 255 limit before each flush.
        for len in [
            COUNT_LANES * COUNT_BLOCKS_PER_FLUSH - 1,
            COUNT_LANES * COUNT_BLOCKS_PER_FLUSH,
            COUNT_LANES * COUNT_BLOCKS_PER_FLUSH + 1,
            1 << 20,
        ] {
            let data = vec![b'x'; len];
            assert_eq!(count_byte(&data, b'x'), len);
            assert_eq!(count_byte(&data, b'y'), 0);
        }
    }

    #[test]
    fn count_byte_matches_reference_for_every_needle() {
        let data = Rng(42).bytes(10_000);
        for needle in 0..=u8::MAX {
            assert_eq!(
                count_byte(&data, needle),
                count_byte_reference(&data, needle),
                "needle {needle:#x}"
            );
        }
    }

    #[test]
    fn first_mismatch_matches_reference_at_every_position() {
        let mut rng = Rng(0xA076_1D64_78BD_642F);
        for len in (0..=600).chain([1_000, 4_096, 4_097, 100_003]) {
            let a = rng.bytes(len);
            assert_eq!(first_mismatch(&a, &a), None, "len {len}");
            // A single differing byte at each position (sampled for large
            // lengths), with both single-bit and full-byte differences.
            let step = (len / 600).max(1);
            for pos in (0..len).step_by(step).chain(len.checked_sub(1)) {
                for flip in [0x01, 0x80, 0xFF] {
                    let mut b = a.clone();
                    b[pos] ^= flip;
                    assert_eq!(
                        first_mismatch(&a, &b),
                        first_mismatch_reference(&a, &b),
                        "len {len} pos {pos} flip {flip:#x}"
                    );
                    assert_eq!(first_mismatch(&a, &b), Some(pos));
                }
            }
        }
    }

    #[test]
    fn first_mismatch_matches_reference_on_prefixes() {
        let data = Rng(99).bytes(2_000);
        for len_a in (0..=600).chain([1_024, 2_000]) {
            for len_b in [0, 1, 7, 8, 9, 255, 256, 257, 600, 1_024, 2_000] {
                let (a, b) = (&data[..len_a], &data[..len_b]);
                assert_eq!(
                    first_mismatch(a, b),
                    first_mismatch_reference(a, b),
                    "len_a {len_a} len_b {len_b}"
                );
            }
        }
    }

    #[test]
    fn first_mismatch_matches_reference_with_multiple_differences() {
        let mut rng = Rng(1234);
        for len in [8, 64, 256, 257, 1_000, 5_000] {
            let a = rng.bytes(len);
            let mut b = a.clone();
            for _ in 0..3 {
                let pos = (rng.next_u64() % len as u64) as usize;
                b[pos] = b[pos].wrapping_add(1);
            }
            assert_eq!(
                first_mismatch(&a, &b),
                first_mismatch_reference(&a, &b),
                "len {len}"
            );
            assert_eq!(
                first_mismatch(&a[1..], &b[1..]),
                first_mismatch_reference(&a[1..], &b[1..]),
                "len {len} offset by 1"
            );
        }
    }
}
