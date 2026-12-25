//! Byte-processing helpers used by the file-sync daemon.
//!
//! All functions here are on the daemon's hot path. They are written so that
//! LLVM can auto-vectorize the inner loops (fixed-size blocks, no early exits
//! inside a block, narrow accumulators where it is provably safe), which keeps
//! them entirely in safe Rust while running many times faster than a
//! byte-at-a-time loop.

const MOD_ADLER: u32 = 65_521;

/// Largest `n` such that `255 * n * (n + 1) / 2 + (n + 1) * (MOD_ADLER - 1)`
/// fits in a `u32`, i.e. the number of bytes that can be summed into the
/// Adler-32 accumulators without reducing modulo `MOD_ADLER` (same constant
/// zlib uses).
const ADLER_NMAX: usize = 5552;

/// Bytes processed per vectorizable Adler-32 block.
const ADLER_BLOCK: usize = 32;

/// Bytes processed between modulo reductions; a whole number of blocks that
/// does not exceed [`ADLER_NMAX`].
const ADLER_CHUNK: usize = ADLER_NMAX / ADLER_BLOCK * ADLER_BLOCK;

/// Computes the Adler-32 checksum of `data`.
///
/// The result matches the checksum defined in RFC 1950 (as used by zlib),
/// starting from the initial value `1`.
///
/// # Examples
///
/// ```
/// assert_eq!(bytehot::adler32(b""), 1);
/// assert_eq!(bytehot::adler32(b"Wikipedia"), 0x11E6_0398);
/// ```
#[must_use]
pub fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;

    // The modulo is only needed once per chunk. With K = ADLER_CHUNK / W
    // blocks per chunk, each lane holds at most `255 * K` in `lane_a` and
    // `255 * K * (K + 1) / 2` in `lane_b` (about 3.8 million), far below
    // `u32::MAX`; the fold below uses `u64`.
    for chunk in data.chunks(ADLER_CHUNK) {
        let mut blocks = chunk.chunks_exact(ADLER_BLOCK);
        let block_count = chunk.len() / ADLER_BLOCK;

        // Lane `i` sees bytes i, i + W, i + 2W, ... (W = ADLER_BLOCK) and keeps
        // its own running `a` and `b`. Updating lanes is a plain vector add.
        let mut lane_a = [0u32; ADLER_BLOCK];
        let mut lane_b = [0u32; ADLER_BLOCK];
        for block in &mut blocks {
            for ((la, lb), &byte) in lane_a.iter_mut().zip(&mut lane_b).zip(block) {
                *la += u32::from(byte);
                *lb += *la;
            }
        }

        // Fold lanes back into the sequential result. For byte j = k*W + i of
        // a run of N = K*W bytes, sequential Adler adds x_j to `a` and
        // (N - j) * x_j = (W * (K - k) - i) * x_j to `b`. Lane sums give
        //   sum(x_j)           = sum_i lane_a[i]
        //   sum((N - j) * x_j) = W * sum_i lane_b[i] - sum_i i * lane_a[i]
        // which is computed in u64 because W * sum(lane_b) can exceed u32.
        let (mut sum_a, mut sum_b, mut index_weighted_a) = (0u64, 0u64, 0u64);
        for (i, (&la, &lb)) in (0u64..).zip(lane_a.iter().zip(&lane_b)) {
            sum_a += u64::from(la);
            sum_b += u64::from(lb);
            index_weighted_a += i * u64::from(la);
        }
        let run_len = (block_count * ADLER_BLOCK) as u64;
        let width = ADLER_BLOCK as u64;
        let new_b = u64::from(b) + run_len * u64::from(a) + width * sum_b - index_weighted_a;
        let new_a = u64::from(a) + sum_a;
        a = reduce(new_a);
        b = reduce(new_b);

        // Leftover bytes (< ADLER_BLOCK) go through the scalar recurrence;
        // a, b < MOD_ADLER here so no overflow is possible.
        for &byte in blocks.remainder() {
            a += u32::from(byte);
            b += a;
        }
        a %= MOD_ADLER;
        b %= MOD_ADLER;
    }
    (b << 16) | a
}

/// Reduces a `u64` modulo [`MOD_ADLER`]; the result always fits in a `u32`.
#[inline]
fn reduce(value: u64) -> u32 {
    #[expect(clippy::cast_possible_truncation, reason = "result is < MOD_ADLER")]
    {
        (value % u64::from(MOD_ADLER)) as u32
    }
}

/// Bytes compared per vectorizable block in [`count_byte`].
const COUNT_BLOCK: usize = 64;

/// Blocks whose match counts can be accumulated in `u8` lanes before they
/// might overflow (each lane gains at most 1 per block).
const COUNT_BLOCKS_PER_FLUSH: usize = u8::MAX as usize;

/// Counts how many times `needle` occurs in `haystack`.
///
/// # Examples
///
/// ```
/// assert_eq!(bytehot::count_byte(b"a\nb\nc", b'\n'), 2);
/// assert_eq!(bytehot::count_byte(b"", b'x'), 0);
/// ```
#[must_use]
pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
    let mut count = 0usize;
    let mut groups = haystack.chunks_exact(COUNT_BLOCK * COUNT_BLOCKS_PER_FLUSH);

    for group in &mut groups {
        count += count_blocks(group, needle);
    }
    let rest = groups.remainder();
    let tail_len = rest.len() % COUNT_BLOCK;
    let (blocks, tail) = rest.split_at(rest.len() - tail_len);
    count += count_blocks(blocks, needle);
    #[expect(clippy::naive_bytecount, reason = "tail is shorter than one block")]
    {
        count += tail.iter().filter(|&&byte| byte == needle).count();
    }
    count
}

/// Counts `needle` in `bytes`, whose length must be a multiple of
/// [`COUNT_BLOCK`] and at most `COUNT_BLOCK * COUNT_BLOCKS_PER_FLUSH`.
#[inline]
fn count_blocks(bytes: &[u8], needle: u8) -> usize {
    debug_assert!(bytes.len().is_multiple_of(COUNT_BLOCK));
    debug_assert!(bytes.len() <= COUNT_BLOCK * COUNT_BLOCKS_PER_FLUSH);

    // One u8 counter per lane: compiles to byte-wise compare + subtract.
    let mut lanes = [0u8; COUNT_BLOCK];
    for block in bytes.chunks_exact(COUNT_BLOCK) {
        for (lane, &byte) in lanes.iter_mut().zip(block) {
            *lane += u8::from(byte == needle);
        }
    }
    lanes.iter().map(|&lane| usize::from(lane)).sum()
}

/// Bytes compared per vectorizable block in [`first_mismatch`].
const MISMATCH_BLOCK: usize = 32;

/// Returns the index of the first position where `a` and `b` differ.
///
/// Only the first `min(a.len(), b.len())` bytes are compared. If they are all
/// equal but the lengths differ, the shorter length is returned. Returns
/// `None` if `a` and `b` are identical.
///
/// # Examples
///
/// ```
/// assert_eq!(bytehot::first_mismatch(b"abcd", b"abXd"), Some(2));
/// assert_eq!(bytehot::first_mismatch(b"abc", b"abcdef"), Some(3));
/// assert_eq!(bytehot::first_mismatch(b"abc", b"abc"), None);
/// ```
#[must_use]
pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    let (short_a, short_b) = (&a[..n], &b[..n]);

    let mut a_blocks = short_a.chunks_exact(MISMATCH_BLOCK);
    let mut b_blocks = short_b.chunks_exact(MISMATCH_BLOCK);
    let mut offset = 0;
    for (block_a, block_b) in (&mut a_blocks).zip(&mut b_blocks) {
        // Whole-block comparison has no data-dependent exit inside the block,
        // so it lowers to a few wide vector compares.
        if block_a != block_b {
            return Some(offset + first_mismatch_in_words(block_a, block_b));
        }
        offset += MISMATCH_BLOCK;
    }

    if let Some(i) = a_blocks
        .remainder()
        .iter()
        .zip(b_blocks.remainder())
        .position(|(x, y)| x != y)
    {
        return Some(offset + i);
    }
    if a.len() == b.len() { None } else { Some(n) }
}

/// Locates the first differing byte of two equally long blocks whose length
/// is a multiple of 8 and which are known to differ.
#[inline]
fn first_mismatch_in_words(a: &[u8], b: &[u8]) -> usize {
    let mut offset = 0;
    for (wa, wb) in a.chunks_exact(8).zip(b.chunks_exact(8)) {
        let wa = u64::from_le_bytes(wa.try_into().expect("chunk is 8 bytes"));
        let wb = u64::from_le_bytes(wb.try_into().expect("chunk is 8 bytes"));
        let diff = wa ^ wb;
        if diff != 0 {
            // Little-endian load: the lowest set bit belongs to the first
            // differing byte.
            return offset + (diff.trailing_zeros() / 8) as usize;
        }
        offset += 8;
    }
    offset
}
