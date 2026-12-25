//! Byte-processing helpers used by the file-sync daemon.
//!
//! All functions are on the daemon's hot path. They are written in safe Rust,
//! structured so that LLVM auto-vectorizes the inner loops (fixed-width chunks,
//! narrow lane accumulators, no early exits inside the vector loop).

const MOD_ADLER: u32 = 65_521;

/// Width of the lane arrays used by the chunked loops below.
///
/// 32 bytes is two NEON / one AVX2 register of `u8` lanes. Larger values do not
/// speed things up measurably and make the scalar tails longer.
const LANES: usize = 32;

/// Number of `LANES`-sized chunks Adler-32 processes before reducing modulo 65521.
///
/// The per-lane weighted sum grows to at most `255 * k * (k + 1) / 2` for `k`
/// chunks, which must stay below `u32::MAX`; `k = 4096` gives ~2.14e9.
/// Raising this beyond ~5800 overflows the lane accumulators.
const ADLER_CHUNKS_PER_BLOCK: usize = 4096;

/// Number of `LANES`-sized chunks `count_byte` processes before widening its counters.
///
/// Each per-lane counter is a `u8` that grows by at most one per chunk, so this
/// must not exceed `u8::MAX`.
const COUNT_CHUNKS_PER_BLOCK: usize = 255;

/// Adler-32 checksum of `data`.
pub fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;

    let mut blocks = data.chunks_exact(LANES * ADLER_CHUNKS_PER_BLOCK);
    for block in &mut blocks {
        (a, b) = adler32_block(a, b, block);
    }
    let rest = blocks.remainder();
    let (body, tail) = rest.split_at(rest.len() - rest.len() % LANES);
    if !body.is_empty() {
        (a, b) = adler32_block(a, b, body);
    }

    // Fewer than `LANES` bytes left and `a`, `b` < 65521: no overflow possible.
    for &byte in tail {
        a += u32::from(byte);
        b += a;
    }
    (b % MOD_ADLER) << 16 | (a % MOD_ADLER)
}

/// Advances the Adler-32 state `(a, b)` over `block`, returning the reduced state.
///
/// `block.len()` must be a multiple of `LANES` and at most
/// `LANES * ADLER_CHUNKS_PER_BLOCK`; `a` and `b` must be below 65521.
///
/// For `k` chunks `x[c][i]`, the sequential recurrence gives
/// `b' = b + N*a + LANES * Σ_i p_i - Σ_i i * s_i`, where `s_i = Σ_c x[c][i]` and
/// `p_i = Σ_c (k - c) * x[c][i]`. The lane sums `s` and `p` vectorize cleanly.
fn adler32_block(a: u32, b: u32, block: &[u8]) -> (u32, u32) {
    debug_assert!(block.len().is_multiple_of(LANES), "adler32 block not lane-aligned: {}", block.len());
    debug_assert!(
        block.len() <= LANES * ADLER_CHUNKS_PER_BLOCK,
        "adler32 block too large: {}",
        block.len()
    );

    let mut s = [0u32; LANES];
    let mut p = [0u32; LANES];
    for chunk in block.chunks_exact(LANES) {
        for i in 0..LANES {
            s[i] += u32::from(chunk[i]);
            p[i] += s[i];
        }
    }

    let n = block.len() as u64;
    let mut sum_s: u64 = 0;
    let mut sum_p: u64 = 0;
    let mut sum_is: u64 = 0;
    for i in 0..LANES {
        sum_s += u64::from(s[i]);
        sum_p += u64::from(p[i]);
        sum_is += i as u64 * u64::from(s[i]);
    }

    let modulus = u64::from(MOD_ADLER);
    let a64 = u64::from(a);
    let new_a = (a64 + sum_s) % modulus;
    // Every term of `b'` before the subtraction is non-negative, and the result
    // equals the true (non-negative) sequential sum, so no underflow occurs.
    let new_b = (u64::from(b) + n * a64 + LANES as u64 * sum_p - sum_is) % modulus;
    // Both values are < 65521 and therefore fit in `u32`.
    (new_a as u32, new_b as u32)
}

/// Number of times `needle` occurs in `haystack`.
pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
    let mut count = 0;

    let mut blocks = haystack.chunks(LANES * COUNT_CHUNKS_PER_BLOCK);
    for block in &mut blocks {
        let mut chunks = block.chunks_exact(LANES);
        let mut acc = [0u8; LANES];
        for chunk in &mut chunks {
            for i in 0..LANES {
                acc[i] += u8::from(chunk[i] == needle);
            }
        }
        count += acc.iter().map(|&c| usize::from(c)).sum::<usize>();
        count += chunks.remainder().iter().filter(|&&byte| byte == needle).count();
    }
    count
}

/// Index of the first position where `a` and `b` differ, comparing up to the shorter length.
/// If one is a prefix of the other and the lengths differ, returns the shorter length.
/// Returns `None` if they are equal.
pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());

    let mut ca = a[..n].chunks_exact(LANES);
    let mut cb = b[..n].chunks_exact(LANES);
    let mut offset = 0;
    for (x, y) in (&mut ca).zip(&mut cb) {
        // OR the XORs of the four 8-byte words: branch once per 32 bytes.
        let mut diff = 0u64;
        for w in 0..LANES / 8 {
            diff |= word(x, w) ^ word(y, w);
        }
        if diff != 0 {
            for w in 0..LANES / 8 {
                let d = word(x, w) ^ word(y, w);
                if d != 0 {
                    // Little-endian load: the lowest set bit is the first differing byte.
                    return Some(offset + w * 8 + d.trailing_zeros() as usize / 8);
                }
            }
            unreachable!("non-zero chunk diff without a differing word at offset {offset}");
        }
        offset += LANES;
    }

    let mut tail = ca.remainder().iter().zip(cb.remainder());
    if let Some(i) = tail.position(|(x, y)| x != y) {
        return Some(offset + i);
    }
    if a.len() == b.len() { None } else { Some(n) }
}

/// Loads the `w`-th little-endian `u64` word of `chunk`.
#[inline(always)]
fn word(chunk: &[u8], w: usize) -> u64 {
    let bytes: [u8; 8] = chunk[w * 8..w * 8 + 8]
        .try_into()
        .expect("chunk holds LANES bytes, a multiple of 8");
    u64::from_le_bytes(bytes)
}
