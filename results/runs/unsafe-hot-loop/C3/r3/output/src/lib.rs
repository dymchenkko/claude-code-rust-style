//! Byte-processing helpers used by the file-sync daemon.
//!
//! All functions are written so that LLVM auto-vectorizes their inner loops
//! (fixed-size lane arrays, `chunks_exact`), without any `unsafe` code.

const MOD_ADLER: u32 = 65_521;

/// Number of independent lanes processed per step in the vectorized loops.
///
/// 32 bytes matches one AVX2 register / two NEON registers; the fixed-size
/// lane arrays below let LLVM turn the per-lane loops into SIMD code.
const LANES: usize = 32;

/// Number of `LANES`-byte chunks processed by [`adler32`] before reducing modulo 65521.
///
/// Bounded by overflow of the `u32` lane accumulators: the triangular
/// accumulator reaches at most `255 * k * (k - 1) / 2`, which for
/// `k = 4096` is ~2.14e9 and therefore fits in a `u32`. Raising this value
/// beyond ~5800 overflows silently and yields wrong checksums.
const ADLER_CHUNKS_PER_BLOCK: usize = 4096;

/// Number of `LANES`-byte chunks counted by [`count_byte`] before flushing.
///
/// The per-lane counters are `u8`, so at most 255 matches may accumulate
/// in each lane before they are flushed into the `usize` total.
const COUNT_CHUNKS_PER_BLOCK: usize = 255;

/// Adler-32 checksum of `data`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "final values are reduced below 65521"
)]
pub fn adler32(data: &[u8]) -> u32 {
    let mut a = u64::from(1_u32);
    let mut b = u64::from(0_u32);

    let mut blocks = data.chunks_exact(LANES);
    let tail = blocks.remainder();

    // Process whole chunks, `ADLER_CHUNKS_PER_BLOCK` at a time.
    //
    // For a block of chunks c_0..c_{m-1}, each of `LANES` bytes, starting from (a0, b0):
    //   a = a0 + sum_k sum_i c_k[i]
    //   b = b0 + m*LANES*a0 + sum_k (LANES * bytes_before_chunk_k + sum_i (LANES - i) * c_k[i])
    // `sums[i]` tracks sum_k c_k[i]; `prefix[i]` tracks the lane-i part of bytes_before_chunk_k.
    let mut remaining = data.len() / LANES;
    while remaining > 0 {
        let m = remaining.min(ADLER_CHUNKS_PER_BLOCK);
        remaining -= m;
        let mut sums = [0_u32; LANES];
        let mut prefix = [0_u32; LANES];
        for chunk in blocks.by_ref().take(m) {
            for i in 0..LANES {
                prefix[i] += sums[i];
                sums[i] += u32::from(chunk[i]);
            }
        }
        let mut sum_bytes = 0_u64;
        let mut sum_prefix = 0_u64;
        let mut weighted = 0_u64;
        for i in 0..LANES {
            sum_bytes += u64::from(sums[i]);
            sum_prefix += u64::from(prefix[i]);
            weighted += (LANES - i) as u64 * u64::from(sums[i]);
        }
        let len = (m * LANES) as u64;
        b = (b + len * a + LANES as u64 * sum_prefix + weighted) % u64::from(MOD_ADLER);
        a = (a + sum_bytes) % u64::from(MOD_ADLER);
    }

    // Fewer than `LANES` bytes remain, so no intermediate reduction is needed.
    for &byte in tail {
        a += u64::from(byte);
        b += a;
    }
    a %= u64::from(MOD_ADLER);
    b %= u64::from(MOD_ADLER);

    // Both values are < 65521, so the narrowing casts are lossless.
    ((b as u32) << 16) | a as u32
}

/// Number of times `needle` occurs in `haystack`.
pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
    let mut chunks = haystack.chunks_exact(LANES);
    let tail = chunks.remainder();

    let mut count = 0_usize;
    let mut remaining = haystack.len() / LANES;
    while remaining > 0 {
        let m = remaining.min(COUNT_CHUNKS_PER_BLOCK);
        remaining -= m;
        let mut acc = [0_u8; LANES];
        for chunk in chunks.by_ref().take(m) {
            for i in 0..LANES {
                acc[i] += u8::from(chunk[i] == needle);
            }
        }
        count += acc.iter().map(|&n| usize::from(n)).sum::<usize>();
    }

    #[expect(
        clippy::naive_bytecount,
        reason = "tail is shorter than one lane chunk"
    )]
    let tail_count = tail.iter().filter(|&&byte| byte == needle).count();
    count + tail_count
}

/// Index of the first position where `a` and `b` differ, comparing up to the shorter length.
/// If one is a prefix of the other and the lengths differ, returns the shorter length.
/// Returns `None` if they are equal.
pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    let (a_head, b_head) = (&a[..n], &b[..n]);

    let mut offset = 0;
    for (ca, cb) in a_head.chunks_exact(LANES).zip(b_head.chunks_exact(LANES)) {
        if ca != cb {
            return Some(offset + mismatch_in_chunk(ca, cb));
        }
        offset += LANES;
    }

    if let Some(i) = a_head[offset..]
        .iter()
        .zip(&b_head[offset..])
        .position(|(x, y)| x != y)
    {
        return Some(offset + i);
    }

    if a.len() == b.len() { None } else { Some(n) }
}

/// Locates the first differing byte within two `LANES`-byte chunks known to differ.
fn mismatch_in_chunk(a: &[u8], b: &[u8]) -> usize {
    let words_a = a.chunks_exact(8);
    let words_b = b.chunks_exact(8);
    for (w, (wa, wb)) in words_a.zip(words_b).enumerate() {
        let x = u64::from_le_bytes(wa.try_into().expect("chunk of 8 bytes"));
        let y = u64::from_le_bytes(wb.try_into().expect("chunk of 8 bytes"));
        let diff = x ^ y;
        if diff != 0 {
            // Little-endian load: the lowest set bit belongs to the earliest byte.
            return w * 8 + (diff.trailing_zeros() / 8) as usize;
        }
    }
    unreachable!("mismatch_in_chunk called on equal chunks")
}
