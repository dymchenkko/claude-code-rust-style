//! Byte-processing helpers used by the file-sync daemon.
//!
//! These functions are on the daemon's hot path, so they are written so that
//! LLVM auto-vectorizes the inner loops (fixed-width lanes, no per-byte
//! branches, no per-byte modulo). Everything is safe Rust; the generated code
//! uses SIMD on both x86-64 and AArch64 without `unsafe` or intrinsics.

const MOD_ADLER: u32 = 65_521;

/// Number of lanes processed in parallel by the Adler-32 inner loop.
///
/// Chosen empirically: on AArch64, 64 lanes ran about 2.5x faster than 16 and
/// 4x faster than 32, and slightly faster than 128.
const ADLER_LANES: usize = 64;

/// Number of `ADLER_LANES`-byte chunks folded into the lane accumulators
/// before reducing modulo `MOD_ADLER`.
///
/// The largest lane accumulator is the weighted sum `p[j]`, bounded by
/// `255 * k * (k - 1) / 2` for `k` chunks. With `k = 4096` that is about
/// 2.14e9, which fits in a `u32`.
const ADLER_CHUNKS_PER_BLOCK: usize = 4096;

/// Bytes per Adler-32 block; a multiple of `ADLER_LANES`.
const ADLER_BLOCK: usize = ADLER_LANES * ADLER_CHUNKS_PER_BLOCK;

/// Adler-32 checksum of `data`.
pub fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for block in data.chunks(ADLER_BLOCK) {
        (a, b) = adler32_block(a, b, block);
    }
    (b << 16) | a
}

/// Advances the Adler-32 state `(a, b)` over `block`, which must be at most
/// `ADLER_BLOCK` bytes long. Both inputs and outputs are reduced modulo
/// `MOD_ADLER`.
///
/// For bytes `x_0 .. x_{n-1}` the update is
///
/// ```text
/// a' = a + sum(x_i)
/// b' = b + n * a + sum((n - i) * x_i)
/// ```
///
/// The bulk of the block is split into `k` chunks of `W = ADLER_LANES` bytes.
/// For byte `i = c * W + j` we have `n - i = (k - c) * W - j`, so per lane `j`
/// we keep `s[j] = sum_c x_{cW+j}` and `p[j] = sum_c (k - 1 - c) * x_{cW+j}`,
/// giving `sum((n - i) * x_i) = W * sum_j (p[j] + s[j]) - sum_j j * s[j]`.
fn adler32_block(a: u32, b: u32, block: &[u8]) -> (u32, u32) {
    debug_assert!(block.len() <= ADLER_BLOCK);
    let chunks = block.chunks_exact(ADLER_LANES);
    let tail = chunks.remainder();
    let bulk_len = block.len() - tail.len();

    let mut s = [0u32; ADLER_LANES];
    let mut p = [0u32; ADLER_LANES];
    for chunk in chunks {
        for j in 0..ADLER_LANES {
            p[j] += s[j];
            s[j] += u32::from(chunk[j]);
        }
    }

    let mut sum_s: u64 = 0;
    let mut sum_ps: u64 = 0;
    let mut sum_js: u64 = 0;
    for j in 0..ADLER_LANES {
        sum_s += u64::from(s[j]);
        sum_ps += u64::from(p[j]) + u64::from(s[j]);
        sum_js += j as u64 * u64::from(s[j]);
    }
    let modulus = u64::from(MOD_ADLER);
    // `sum_ps * W >= sum_js` because the weights `n - i` are all positive.
    let weighted = sum_ps * ADLER_LANES as u64 - sum_js;
    let a64 = u64::from(a);
    let mut b64 = (u64::from(b) + bulk_len as u64 * a64 + weighted) % modulus;
    let mut a64 = (a64 + sum_s) % modulus;

    // Fewer than `ADLER_LANES` bytes remain, so neither sum can overflow.
    for &byte in tail {
        a64 += u64::from(byte);
        b64 += a64;
    }
    ((a64 % modulus) as u32, (b64 % modulus) as u32)
}

/// Number of lanes used by `count_byte`.
const COUNT_LANES: usize = 32;

/// Chunks folded into the `u8` lane counters before they could overflow.
const COUNT_CHUNKS_PER_BLOCK: usize = u8::MAX as usize;

/// Number of times `needle` occurs in `haystack`.
pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
    let mut count = 0;
    for block in haystack.chunks(COUNT_LANES * COUNT_CHUNKS_PER_BLOCK) {
        let chunks = block.chunks_exact(COUNT_LANES);
        let tail = chunks.remainder();
        // Byte-wide counters let each SIMD compare feed a single byte add.
        let mut lanes = [0u8; COUNT_LANES];
        for chunk in chunks {
            for j in 0..COUNT_LANES {
                lanes[j] += u8::from(chunk[j] == needle);
            }
        }
        count += lanes.iter().map(|&n| usize::from(n)).sum::<usize>();
        count += tail.iter().filter(|&&byte| byte == needle).count();
    }
    count
}

/// Bytes compared per step by `first_mismatch`.
const MISMATCH_CHUNK: usize = 64;

/// Index of the first position where `a` and `b` differ, comparing up to the shorter length.
/// If one is a prefix of the other and the lengths differ, returns the shorter length.
/// Returns `None` if they are equal.
pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    let (head_a, head_b) = (&a[..n], &b[..n]);

    // Skip equal chunks using the platform's optimized `bcmp`.
    let mut offset = 0;
    for (ca, cb) in head_a
        .chunks_exact(MISMATCH_CHUNK)
        .zip(head_b.chunks_exact(MISMATCH_CHUNK))
    {
        if ca != cb {
            return Some(offset + first_mismatch_in(ca, cb));
        }
        offset += MISMATCH_CHUNK;
    }
    let (ta, tb) = (&head_a[offset..], &head_b[offset..]);
    if ta != tb {
        return Some(offset + first_mismatch_in(ta, tb));
    }

    if a.len() == b.len() { None } else { Some(n) }
}

/// Returns the index of the first differing byte of two equal-length slices
/// that are known to differ.
fn first_mismatch_in(a: &[u8], b: &[u8]) -> usize {
    debug_assert_eq!(a.len(), b.len());
    let words_a = a.chunks_exact(8);
    let words_b = b.chunks_exact(8);
    let mut offset = 0;
    for (wa, wb) in words_a.clone().zip(words_b.clone()) {
        // Little-endian load puts the earliest byte in the lowest bits.
        let wa = u64::from_le_bytes(wa.try_into().unwrap());
        let wb = u64::from_le_bytes(wb.try_into().unwrap());
        let diff = wa ^ wb;
        if diff != 0 {
            return offset + (diff.trailing_zeros() / 8) as usize;
        }
        offset += 8;
    }
    let tail = words_a
        .remainder()
        .iter()
        .zip(words_b.remainder())
        .position(|(x, y)| x != y);
    offset + tail.expect("slices passed to first_mismatch_in must differ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original, straightforward implementations, used as oracles.
    mod reference {
        use super::super::MOD_ADLER;

        pub fn adler32(data: &[u8]) -> u32 {
            let mut a: u32 = 1;
            let mut b: u32 = 0;
            for &byte in data {
                a = (a + u32::from(byte)) % MOD_ADLER;
                b = (b + a) % MOD_ADLER;
            }
            (b << 16) | a
        }

        pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
            let mut count = 0;
            #[allow(clippy::needless_range_loop)] // Kept verbatim as the oracle.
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

    /// Small deterministic xorshift64* generator, to avoid new dependencies.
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

    /// Lengths around every internal chunk and block boundary.
    fn interesting_lengths() -> Vec<usize> {
        let mut lengths: Vec<usize> = (0..300).collect();
        for boundary in [
            MISMATCH_CHUNK,
            COUNT_LANES * COUNT_CHUNKS_PER_BLOCK,
            5_552, // zlib's NMAX.
            ADLER_BLOCK,
            2 * ADLER_BLOCK,
        ] {
            for delta in [-33, -32, -31, -1, 0, 1, 31, 32, 33] {
                lengths.push(boundary.saturating_add_signed(delta));
            }
        }
        lengths
    }

    #[test]
    fn adler32_matches_known_values() {
        assert_eq!(adler32(b""), 1);
        assert_eq!(adler32(b"a"), 0x0062_0062);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
    }

    #[test]
    fn adler32_matches_reference_on_random_data() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for len in interesting_lengths() {
            let data = rng.bytes(len);
            assert_eq!(adler32(&data), reference::adler32(&data), "len {len}");
        }
        for _ in 0..50 {
            let len = rng.below(3 * ADLER_BLOCK);
            let data = rng.bytes(len);
            assert_eq!(adler32(&data), reference::adler32(&data));
        }
    }

    #[test]
    fn adler32_matches_reference_on_extreme_bytes() {
        // All-0xFF maximizes every accumulator, exercising overflow bounds.
        for byte in [0x00, 0xff] {
            for len in interesting_lengths() {
                let data = vec![byte; len];
                assert_eq!(adler32(&data), reference::adler32(&data), "len {len}");
            }
        }
        let data = vec![0xff; 5 * ADLER_BLOCK + 17];
        assert_eq!(adler32(&data), reference::adler32(&data));
    }

    #[test]
    fn count_byte_matches_reference() {
        let mut rng = Rng(0x0123_4567_89ab_cdef);
        for len in interesting_lengths() {
            // A small alphabet makes matches frequent.
            let data: Vec<u8> = rng.bytes(len).iter().map(|b| b % 4).collect();
            for needle in [0, 3, 4] {
                assert_eq!(
                    count_byte(&data, needle),
                    reference::count_byte(&data, needle),
                    "len {len}, needle {needle}"
                );
            }
        }
        for _ in 0..50 {
            let len = rng.below(100_000);
            let data = rng.bytes(len);
            let needle = rng.next_u64() as u8;
            assert_eq!(
                count_byte(&data, needle),
                reference::count_byte(&data, needle)
            );
        }
    }

    #[test]
    fn count_byte_does_not_overflow_lane_counters() {
        for len in interesting_lengths() {
            let data = vec![7u8; len];
            assert_eq!(count_byte(&data, 7), len);
            assert_eq!(count_byte(&data, 8), 0);
        }
        let data = vec![7u8; 1_000_003];
        assert_eq!(count_byte(&data, 7), 1_000_003);
    }

    #[test]
    fn first_mismatch_matches_reference_for_single_differences() {
        let mut rng = Rng(0xdead_beef_cafe_f00d);
        for len in interesting_lengths().into_iter().filter(|&n| n <= 20_000) {
            let a = rng.bytes(len);
            assert_eq!(first_mismatch(&a, &a), None);
            // Check every position for short inputs, a sample for long ones.
            let positions: Vec<usize> = if len <= 300 {
                (0..len).collect()
            } else {
                (0..64)
                    .map(|_| rng.below(len))
                    .chain([0, len - 1])
                    .collect()
            };
            for pos in positions {
                let mut b = a.clone();
                b[pos] ^= 1 << rng.below(8);
                assert_eq!(first_mismatch(&a, &b), Some(pos), "len {len}");
                assert_eq!(first_mismatch(&a, &b), reference::first_mismatch(&a, &b));
            }
        }
    }

    #[test]
    fn first_mismatch_matches_reference_for_prefixes_and_random_pairs() {
        let mut rng = Rng(0x5555_aaaa_3333_cccc);
        for len in interesting_lengths().into_iter().filter(|&n| n <= 20_000) {
            let a = rng.bytes(len);
            for cut in [0, len / 2, len.saturating_sub(1)] {
                let b = &a[..cut];
                assert_eq!(first_mismatch(&a, b), reference::first_mismatch(&a, b));
                assert_eq!(first_mismatch(b, &a), reference::first_mismatch(b, &a));
            }
            // Independent random inputs of differing lengths.
            let b_len = rng.below(len + 2);
            let b = rng.bytes(b_len);
            assert_eq!(first_mismatch(&a, &b), reference::first_mismatch(&a, &b));
            // Several differences: the earliest one must win.
            let mut c = a.clone();
            for _ in 0..3.min(len) {
                c[rng.below(len)] ^= 0x80;
            }
            assert_eq!(first_mismatch(&a, &c), reference::first_mismatch(&a, &c));
        }
    }
}
