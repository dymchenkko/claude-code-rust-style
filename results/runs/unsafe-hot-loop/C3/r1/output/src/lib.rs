//! Byte-processing helpers used by the file-sync daemon.
//!
//! All functions are written in safe Rust. They process input in fixed-size
//! chunks with independent per-lane accumulators so that the compiler can
//! auto-vectorize the inner loops (NEON on aarch64, SSE2/AVX2 on x86-64),
//! and fall back to a scalar loop for the remaining tail bytes.

/// Largest prime below 2^16, the Adler-32 modulus (RFC 1950).
const MOD_ADLER: u32 = 65_521;

/// Number of SIMD-style lanes used by the chunked loops.
///
/// 64 bytes is four NEON / two AVX2 registers worth of `u8`s. It was chosen by
/// benchmarking on aarch64: 32 lanes left Adler-32 about 5x slower because the
/// compiler vectorized it poorly, 128 lanes was slightly slower again.
/// `ADLER_BLOCK` is derived from it and stays a multiple of it.
const LANES: usize = LANES_U32 as usize;

/// `LANES` as a `u32`, for Adler-32 arithmetic.
const LANES_U32: u32 = 64;

/// Bytes processed between two Adler-32 modulo reductions.
///
/// The classic zlib bound `NMAX = 5552` is the largest `n` for which
/// `255 * n * (n + 1) / 2 + (n + 1) * (MOD_ADLER - 1) < 2^32`, i.e. `b`
/// cannot overflow a `u32` before reducing. We round it down to a multiple of
/// `LANES` (5504) so every block consists of whole chunks.
const ADLER_BLOCK: usize = 5552 / LANES * LANES;

/// Bytes compared per `memcmp` call in `first_mismatch`.
///
/// Large enough to amortize the call overhead, small enough that rescanning
/// the chunk holding the first difference stays cheap.
const MISMATCH_CHUNK: usize = 256;

/// Chunks per `count_byte` block; each per-lane `u8` counter can grow by at
/// most one per chunk, so 255 is the maximum before it could overflow.
const COUNT_BLOCK_CHUNKS: usize = 255;

/// Adler-32 checksum of `data`.
#[must_use]
pub fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;

    let mut blocks = data.chunks_exact(ADLER_BLOCK);
    for block in &mut blocks {
        adler_chunks(block, &mut a, &mut b);
        a %= MOD_ADLER;
        b %= MOD_ADLER;
    }

    let rest = blocks.remainder();
    let mut chunks = rest.chunks_exact(LANES);
    adler_chunks_iter(&mut chunks, &mut a, &mut b);
    for &byte in chunks.remainder() {
        a += u32::from(byte);
        b += a;
    }
    a %= MOD_ADLER;
    b %= MOD_ADLER;

    (b << 16) | a
}

/// Adds all whole `LANES`-sized chunks of `block` to `a` and `b` without reducing.
///
/// `block.len()` must not exceed `ADLER_BLOCK`, and `a`, `b` must already be
/// reduced, so the unreduced sums cannot overflow.
fn adler_chunks(block: &[u8], a: &mut u32, b: &mut u32) {
    adler_chunks_iter(&mut block.chunks_exact(LANES), a, b);
}

/// Lane-parallel Adler-32 update over a run of `LANES`-byte chunks.
///
/// For a run of `k` chunks (length `L = LANES * k`) the byte at chunk `j`,
/// lane `i` contributes to `b` with weight `L - (LANES * j + i)`. Splitting
/// this weight as `LANES * (k - 1 - j) + (LANES - i)` lets us keep two
/// per-lane vectors:
///
/// - `sum[i]`: plain sum of lane `i` bytes (gives `a` and the `LANES - i` part),
/// - `prefix[i]`: sum over chunks of `sum[i]` *before* adding that chunk
///   (gives the `k - 1 - j` part).
///
/// Both are plain element-wise adds, which vectorize well.
fn adler_chunks_iter(chunks: &mut std::slice::ChunksExact<'_, u8>, a: &mut u32, b: &mut u32) {
    let mut sum = [0_u32; LANES];
    let mut prefix = [0_u32; LANES];
    let mut k: u32 = 0;

    for chunk in chunks {
        for i in 0..LANES {
            prefix[i] += sum[i];
            sum[i] += u32::from(chunk[i]);
        }
        k += 1;
    }
    if k == 0 {
        return;
    }

    let mut byte_sum: u32 = 0;
    let mut weighted: u32 = 0;
    let mut prefix_sum: u32 = 0;
    let mut weight = LANES_U32;
    for (&s, &p) in sum.iter().zip(&prefix) {
        byte_sum += s;
        weighted += weight * s;
        prefix_sum += p;
        weight -= 1;
    }

    // `LANES * k <= ADLER_BLOCK`, so `len` and every term below fit in u32.
    let len = LANES_U32 * k;
    *b += len * *a + LANES_U32 * prefix_sum + weighted;
    *a += byte_sum;
}

/// Number of times `needle` occurs in `haystack`.
#[must_use]
pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
    let mut count = 0_usize;

    let mut blocks = haystack.chunks_exact(LANES * COUNT_BLOCK_CHUNKS);
    for block in &mut blocks {
        // Per-lane u8 counters; at most COUNT_BLOCK_CHUNKS (255) increments each.
        let mut acc = [0_u8; LANES];
        for chunk in block.chunks_exact(LANES) {
            for i in 0..LANES {
                acc[i] += u8::from(chunk[i] == needle);
            }
        }
        count += acc.iter().map(|&c| usize::from(c)).sum::<usize>();
    }

    let rest = blocks.remainder();
    let mut chunks = rest.chunks_exact(LANES);
    let mut acc = [0_u8; LANES];
    for chunk in &mut chunks {
        for i in 0..LANES {
            acc[i] += u8::from(chunk[i] == needle);
        }
    }
    count += acc.iter().map(|&c| usize::from(c)).sum::<usize>();
    count += chunks.remainder().iter().filter(|&&x| x == needle).count();
    count
}

/// Index of the first position where `a` and `b` differ, comparing up to the shorter length.
///
/// If one is a prefix of the other and the lengths differ, returns the shorter length.
/// Returns `None` if they are equal.
#[must_use]
pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    let (a_head, b_head) = (&a[..n], &b[..n]);

    let mut offset = 0;
    let mut ca = a_head.chunks_exact(MISMATCH_CHUNK);
    let mut cb = b_head.chunks_exact(MISMATCH_CHUNK);
    for (x, y) in (&mut ca).zip(&mut cb) {
        // Slice equality lowers to an optimized `memcmp`; only the chunk
        // containing the difference is rescanned byte by byte.
        if x != y {
            return Some(offset + first_diff_scalar(x, y));
        }
        offset += MISMATCH_CHUNK;
    }

    let (ra, rb) = (ca.remainder(), cb.remainder());
    if ra != rb {
        return Some(offset + first_diff_scalar(ra, rb));
    }
    if a.len() == b.len() { None } else { Some(n) }
}

/// Index of the first differing byte of two equally long slices known to differ.
fn first_diff_scalar(x: &[u8], y: &[u8]) -> usize {
    x.iter()
        .zip(y)
        .position(|(p, q)| p != q)
        .expect("caller guarantees the slices differ")
}
