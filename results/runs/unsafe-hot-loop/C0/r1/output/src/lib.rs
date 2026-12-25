//! Byte-processing helpers used by the file-sync daemon.
//!
//! These functions sit on a hot path, so they are written in a way that lets
//! LLVM auto-vectorize them (fixed-width lane arrays, deferred reductions)
//! while staying in safe Rust. The straightforward reference implementations
//! live in the test module and are used to check the fast versions.

const MOD_ADLER: u32 = 65_521;

/// Lane width (bytes per chunk) for the vectorized Adler-32 inner loop.
const ADLER_LANES: usize = 64;
/// Max chunks per block before the per-lane accumulators must be folded.
///
/// Per-lane bounds after `C` chunks: `sum <= 255*C`,
/// `prev <= 255*C*(C-1)/2`. With C = 4096 that is < 2.14e9, which fits in a
/// `u32`. The fold is done in `u64`.
const ADLER_BLOCK_CHUNKS: usize = 4096;

/// Adler-32 checksum of `data`.
pub fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;

    let mut chunks = data.chunks_exact(ADLER_LANES);
    let remainder = chunks.remainder();

    // Process whole chunks in blocks of up to ADLER_BLOCK_CHUNKS chunks.
    //
    // For a run of C chunks of W bytes, with x[c][j] the j-th byte of chunk c:
    //   a' = a + sum_{c,j} x[c][j]
    //   b' = b + C*W*a + W * sum_c (bytes in chunks before c)
    //          + sum_j (W - j) * sum_c x[c][j]
    // We keep per-lane `sum[j] = sum_c x[c][j]` and
    // `prev[j] = sum_c (sum[j] before chunk c)`, so that
    //   sum_c (bytes in chunks before c) = sum_j prev[j].
    loop {
        let mut sum = [0u32; ADLER_LANES];
        let mut prev = [0u32; ADLER_LANES];
        let mut n_chunks: usize = 0;
        for chunk in chunks.by_ref().take(ADLER_BLOCK_CHUNKS) {
            let chunk: &[u8; ADLER_LANES] = chunk.try_into().unwrap();
            for j in 0..ADLER_LANES {
                prev[j] += sum[j];
                sum[j] += u32::from(chunk[j]);
            }
            n_chunks += 1;
        }
        if n_chunks == 0 {
            break;
        }

        let mut s_sum: u64 = 0;
        let mut s_prev: u64 = 0;
        let mut s_weighted: u64 = 0;
        for j in 0..ADLER_LANES {
            s_sum += u64::from(sum[j]);
            s_prev += u64::from(prev[j]);
            s_weighted += (ADLER_LANES - j) as u64 * u64::from(sum[j]);
        }
        let m = u64::from(MOD_ADLER);
        let new_b = u64::from(b)
            + (n_chunks * ADLER_LANES) as u64 * u64::from(a)
            + ADLER_LANES as u64 * s_prev
            + s_weighted;
        let new_a = u64::from(a) + s_sum;
        a = (new_a % m) as u32;
        b = (new_b % m) as u32;
    }

    // Fewer than ADLER_LANES bytes remain: a < 65521 + 31*255 and
    // b < 65521 + 31*(65521 + 31*255), so no overflow without per-step modulo.
    for &byte in remainder {
        a += u32::from(byte);
        b += a;
    }
    a %= MOD_ADLER;
    b %= MOD_ADLER;

    (b << 16) | a
}

/// Lane width for the vectorized byte counter.
const COUNT_LANES: usize = 64;

/// Number of times `needle` occurs in `haystack`.
pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
    let mut chunks = haystack.chunks_exact(COUNT_LANES);
    let remainder = chunks.remainder();
    let mut count = 0usize;

    // Count matches into u8 lanes; flush every 255 chunks before they overflow.
    loop {
        let mut lanes = [0u8; COUNT_LANES];
        let mut any = false;
        for chunk in chunks.by_ref().take(255) {
            let chunk: &[u8; COUNT_LANES] = chunk.try_into().unwrap();
            for j in 0..COUNT_LANES {
                lanes[j] += u8::from(chunk[j] == needle);
            }
            any = true;
        }
        if !any {
            break;
        }
        count += lanes.iter().map(|&x| usize::from(x)).sum::<usize>();
    }

    count + remainder.iter().filter(|&&x| x == needle).count()
}

/// Index of the first position where `a` and `b` differ, comparing up to the shorter length.
/// If one is a prefix of the other and the lengths differ, returns the shorter length.
/// Returns `None` if they are equal.
pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    const BLOCK: usize = 64;
    const WORD: usize = 8;

    let same_len = a.len() == b.len();
    let n = a.len().min(b.len());
    let (a, b) = (&a[..n], &b[..n]);
    let mut i = 0;

    // Fast skip over equal 64-byte blocks (vectorizes to wide compares).
    while i + BLOCK <= n {
        let x: &[u8; BLOCK] = a[i..i + BLOCK].try_into().unwrap();
        let y: &[u8; BLOCK] = b[i..i + BLOCK].try_into().unwrap();
        if x != y {
            break;
        }
        i += BLOCK;
    }

    // Locate the mismatch word by word. Loading little-endian makes the first
    // differing byte correspond to the lowest set bits of the XOR.
    while i + WORD <= n {
        let x = u64::from_le_bytes(a[i..i + WORD].try_into().unwrap());
        let y = u64::from_le_bytes(b[i..i + WORD].try_into().unwrap());
        let diff = x ^ y;
        if diff != 0 {
            return Some(i + (diff.trailing_zeros() / 8) as usize);
        }
        i += WORD;
    }

    while i < n {
        if a[i] != b[i] {
            return Some(i);
        }
        i += 1;
    }

    if same_len { None } else { Some(n) }
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)] // reference impls are kept verbatim
mod tests {
    use super::*;

    // ---- Original implementations, kept verbatim as the reference. ----

    fn adler32_ref(data: &[u8]) -> u32 {
        let mut a: u32 = 1;
        let mut b: u32 = 0;
        for &byte in data {
            a = (a + u32::from(byte)) % MOD_ADLER;
            b = (b + a) % MOD_ADLER;
        }
        (b << 16) | a
    }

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

    // ---- Deterministic test data (no external deps). ----

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            // xorshift64*
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }
        fn bytes(&mut self, n: usize) -> Vec<u8> {
            (0..n).map(|_| self.next() as u8).collect()
        }
    }

    /// Lengths covering empty, tiny, every lane/block boundary +-1, and large.
    fn interesting_lengths() -> Vec<usize> {
        let mut v: Vec<usize> = (0..=300).collect();
        for base in [
            ADLER_LANES * ADLER_BLOCK_CHUNKS,
            COUNT_LANES * 255,
            5552,
            65_536,
            1 << 20,
        ] {
            for d in [0usize, 1, 31, 32, 33, 63, 64, 65] {
                v.push(base + d);
                v.push(base.saturating_sub(d));
            }
            v.push(2 * base + 7);
        }
        v.sort_unstable();
        v.dedup();
        v
    }

    #[test]
    fn adler32_matches_reference_random() {
        let mut rng = Rng(0x1234_5678_9ABC_DEF0);
        for len in interesting_lengths() {
            let data = rng.bytes(len);
            assert_eq!(adler32(&data), adler32_ref(&data), "len={len}");
        }
    }

    #[test]
    fn adler32_matches_reference_extreme_bytes() {
        // All-0xFF maximizes every accumulator: the worst case for overflow.
        for len in interesting_lengths() {
            for fill in [0x00u8, 0x01, 0x7F, 0xFF] {
                let data = vec![fill; len];
                assert_eq!(adler32(&data), adler32_ref(&data), "len={len} fill={fill:#x}");
            }
        }
        // Long run of 0xFF spanning many blocks.
        let data = vec![0xFFu8; 3 * ADLER_LANES * ADLER_BLOCK_CHUNKS + 12_345];
        assert_eq!(adler32(&data), adler32_ref(&data));
    }

    #[test]
    fn adler32_known_vectors() {
        assert_eq!(adler32(b""), 1);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn adler32_unaligned_subslices() {
        let mut rng = Rng(42);
        let data = rng.bytes(10_000);
        for start in 0..70 {
            for end in [start, start + 1, start + 100, 5_000, 10_000 - start] {
                let s = &data[start..end.max(start)];
                assert_eq!(adler32(s), adler32_ref(s), "start={start} end={end}");
            }
        }
    }

    #[test]
    fn count_byte_matches_reference() {
        let mut rng = Rng(0xDEAD_BEEF);
        for len in interesting_lengths() {
            let data = rng.bytes(len);
            for needle in [0u8, 1, 0x80, 0xFF, data.first().copied().unwrap_or(7)] {
                assert_eq!(
                    count_byte(&data, needle),
                    count_byte_ref(&data, needle),
                    "len={len} needle={needle}"
                );
            }
        }
    }

    #[test]
    fn count_byte_all_match_no_lane_overflow() {
        // Every byte matches: lanes hit exactly 255 before each flush.
        for len in interesting_lengths() {
            let data = vec![b'\n'; len];
            assert_eq!(count_byte(&data, b'\n'), len, "len={len}");
            assert_eq!(count_byte(&data, b'x'), 0, "len={len}");
        }
    }

    #[test]
    fn count_byte_low_entropy() {
        // Small alphabet so every needle has many hits.
        let mut rng = Rng(7);
        let data: Vec<u8> = (0..200_003).map(|_| (rng.next() % 3) as u8).collect();
        for needle in 0..=3u8 {
            assert_eq!(count_byte(&data, needle), count_byte_ref(&data, needle));
        }
    }

    #[test]
    fn first_mismatch_equal_and_prefix() {
        let mut rng = Rng(99);
        for len in interesting_lengths() {
            let a = rng.bytes(len);
            let b = a.clone();
            assert_eq!(first_mismatch(&a, &b), first_mismatch_ref(&a, &b), "len={len}");
            assert_eq!(first_mismatch(&a, &b), None);
            // Prefix cases, both argument orders.
            for cut in [0, len / 2, len.saturating_sub(1)] {
                let p = &a[..cut];
                assert_eq!(first_mismatch(p, &a), first_mismatch_ref(p, &a));
                assert_eq!(first_mismatch(&a, p), first_mismatch_ref(&a, p));
            }
        }
    }

    #[test]
    fn first_mismatch_every_position() {
        // A single differing byte at every position (and every bit within it)
        // across block and word boundaries.
        let mut rng = Rng(5);
        let a = rng.bytes(300);
        for len in [0usize, 1, 7, 8, 9, 63, 64, 65, 127, 128, 129, 300] {
            for pos in 0..len {
                for bit in 0..8 {
                    let mut b = a[..len].to_vec();
                    b[pos] ^= 1 << bit;
                    let x = &a[..len];
                    assert_eq!(first_mismatch(x, &b), first_mismatch_ref(x, &b));
                    assert_eq!(first_mismatch(x, &b), Some(pos));
                    // Different lengths with mismatch before the end.
                    assert_eq!(first_mismatch(&a, &b), first_mismatch_ref(&a, &b));
                }
            }
        }
    }

    #[test]
    fn first_mismatch_random_multiple_diffs() {
        let mut rng = Rng(0xABCDEF);
        for len in interesting_lengths() {
            let a = rng.bytes(len);
            let mut b = a.clone();
            if len > 0 {
                for _ in 0..3 {
                    let p = (rng.next() as usize) % len;
                    b[p] = b[p].wrapping_add(1 + (rng.next() % 255) as u8);
                }
            }
            let extra = (rng.next() % 3) as usize;
            b.extend(std::iter::repeat_n(0u8, extra));
            assert_eq!(first_mismatch(&a, &b), first_mismatch_ref(&a, &b), "len={len}");
            assert_eq!(first_mismatch(&b, &a), first_mismatch_ref(&b, &a), "len={len}");
        }
    }
}
