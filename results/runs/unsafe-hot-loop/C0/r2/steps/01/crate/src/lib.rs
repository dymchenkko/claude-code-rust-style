//! Byte-processing helpers used by the file-sync daemon.
//!
//! All three functions are written in safe Rust, shaped so that LLVM
//! auto-vectorizes the inner loops (NEON on aarch64, SSE2/AVX2 on x86-64).

const MOD_ADLER: u32 = 65_521;

/// Lane width for the vectorized Adler-32 inner loop.
const ADLER_LANES: usize = 64;
/// Number of `ADLER_LANES`-byte blocks per chunk before reducing modulo 65521.
///
/// Per-lane accumulators are `u32`:
/// * `sums[j]`     <= 255 * BLOCKS                    = 1_044_480
/// * `weighted[j]` <= 255 * BLOCKS * (BLOCKS - 1) / 2  ~= 2.14e9  < u32::MAX
const ADLER_BLOCKS: usize = 4096;
const _: () = assert!(255 * ADLER_BLOCKS * (ADLER_BLOCKS - 1) / 2 <= u32::MAX as usize);

/// Adler-32 checksum of `data`.
pub fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;

    // For a chunk d[0..L] starting from (a0, b0):
    //   a = a0 + sum(d[i])
    //   b = b0 + L*a0 + sum((L - i) * d[i])
    // Splitting i = k*W + j (block k of K, lane j of W), L - i = W*(K-1-k) + (W-j), so
    //   sum((L-i) d[i]) = W * sum_j weighted[j] + sum_j (W - j) * sums[j]
    // where, per lane, `weighted` accumulates `sums` *before* each block is added.
    let mut chunks = data.chunks_exact(ADLER_LANES);
    loop {
        let mut sums = [0u32; ADLER_LANES];
        let mut weighted = [0u32; ADLER_LANES];
        let mut blocks = 0usize;
        for block in chunks.by_ref().take(ADLER_BLOCKS) {
            let block: &[u8; ADLER_LANES] = block.try_into().unwrap();
            for j in 0..ADLER_LANES {
                weighted[j] += sums[j];
                sums[j] += u32::from(block[j]);
            }
            blocks += 1;
        }
        if blocks == 0 {
            break;
        }
        let len = (blocks * ADLER_LANES) as u64;
        let mut s: u64 = 0;
        let mut w: u64 = 0;
        for j in 0..ADLER_LANES {
            s += u64::from(sums[j]);
            w += ADLER_LANES as u64 * u64::from(weighted[j])
                + (ADLER_LANES - j) as u64 * u64::from(sums[j]);
        }
        let m = u64::from(MOD_ADLER);
        let new_b = (u64::from(b) + len * u64::from(a) + w) % m;
        let new_a = (u64::from(a) + s) % m;
        a = new_a as u32;
        b = new_b as u32;
        if blocks < ADLER_BLOCKS {
            break;
        }
    }

    // Fewer than ADLER_LANES bytes remain: a < 65521 + 63*255, b stays far below u32::MAX.
    for &byte in chunks.remainder() {
        a += u32::from(byte);
        b += a;
    }
    a %= MOD_ADLER;
    b %= MOD_ADLER;
    (b << 16) | a
}

/// Lane width for the vectorized byte counter.
const COUNT_LANES: usize = 32;
/// Blocks per batch: per-lane `u8` counters can absorb at most 255 increments.
const COUNT_BLOCKS: usize = 255;

/// Number of times `needle` occurs in `haystack`.
pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
    let mut count = 0usize;
    let mut chunks = haystack.chunks_exact(COUNT_LANES);
    loop {
        let mut acc = [0u8; COUNT_LANES];
        let mut blocks = 0usize;
        for block in chunks.by_ref().take(COUNT_BLOCKS) {
            let block: &[u8; COUNT_LANES] = block.try_into().unwrap();
            for j in 0..COUNT_LANES {
                acc[j] += u8::from(block[j] == needle);
            }
            blocks += 1;
        }
        count += acc.iter().map(|&c| usize::from(c)).sum::<usize>();
        if blocks < COUNT_BLOCKS {
            break;
        }
    }
    count
        + chunks
            .remainder()
            .iter()
            .filter(|&&byte| byte == needle)
            .count()
}

/// Bytes compared per step in `first_mismatch`.
const MISMATCH_BLOCK: usize = 64;

/// Index of the first position where `a` and `b` differ, comparing up to the shorter length.
/// If one is a prefix of the other and the lengths differ, returns the shorter length.
/// Returns `None` if they are equal.
pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    let (sa, sb) = (&a[..n], &b[..n]);

    let mut ba = sa.chunks_exact(MISMATCH_BLOCK);
    let mut bb = sb.chunks_exact(MISMATCH_BLOCK);
    let mut offset = 0usize;
    for (ca, cb) in ba.by_ref().zip(bb.by_ref()) {
        let ca: &[u8; MISMATCH_BLOCK] = ca.try_into().unwrap();
        let cb: &[u8; MISMATCH_BLOCK] = cb.try_into().unwrap();
        if ca != cb {
            return Some(offset + mismatch_in_block(ca, cb));
        }
        offset += MISMATCH_BLOCK;
    }
    if let Some(j) = ba
        .remainder()
        .iter()
        .zip(bb.remainder())
        .position(|(x, y)| x != y)
    {
        return Some(offset + j);
    }
    if a.len() == b.len() { None } else { Some(n) }
}

/// Position of the first differing byte in two blocks known to differ.
#[inline]
fn mismatch_in_block(a: &[u8; MISMATCH_BLOCK], b: &[u8; MISMATCH_BLOCK]) -> usize {
    for w in 0..MISMATCH_BLOCK / 8 {
        let x = u64::from_le_bytes(a[w * 8..w * 8 + 8].try_into().unwrap());
        let y = u64::from_le_bytes(b[w * 8..w * 8 + 8].try_into().unwrap());
        let diff = x ^ y;
        if diff != 0 {
            // Little-endian load: the lowest-addressed byte is the least significant.
            return w * 8 + (diff.trailing_zeros() / 8) as usize;
        }
    }
    unreachable!("blocks were reported unequal")
}
