//! Byte-processing helpers used by the file-sync daemon.
//!
//! All three functions are written in safe Rust, structured so that LLVM can
//! auto-vectorize the inner loops (NEON on aarch64, SSE2/AVX2 on x86_64).

const MOD_ADLER: u32 = 65_521;

/// Largest n such that 255·n·(n+1)/2 + (n+1)·(MOD_ADLER-1) fits in a u32
/// (zlib's NMAX), rounded down to a multiple of `ADLER_CHUNK`.
const ADLER_NMAX: usize = 5552 / ADLER_CHUNK * ADLER_CHUNK;
const ADLER_CHUNK: usize = 64;

/// Adler-32 checksum of `data`.
pub fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;

    // Defer the modulo: within an NMAX-sized block the true (unreduced) sums
    // cannot overflow a u32, so reducing once per block gives identical results.
    for block in data.chunks(ADLER_NMAX) {
        let mut chunks = block.chunks_exact(ADLER_CHUNK);
        let k = (block.len() / ADLER_CHUNK) as u32;

        // Lane-wise accumulators (purely element-wise, so they vectorize):
        //   lane[i]  = Σ_j x[j][i]                 (column sums)
        //   prev[i]  = Σ_j Σ_{j'<j} x[j'][i]       (column sums seen before chunk j)
        // For a block of k chunks of C bytes starting with sums (a, b):
        //   a' = a + Σ lane[i]
        //   b' = b + k·C·a + C·Σ prev[i] + Σ (C - i)·lane[i]
        let mut lane = [0u32; ADLER_CHUNK];
        let mut prev = [0u32; ADLER_CHUNK];
        for chunk in &mut chunks {
            for i in 0..ADLER_CHUNK {
                prev[i] += lane[i];
                lane[i] += u32::from(chunk[i]);
            }
        }
        let mut sum = 0u32;
        let mut weighted = 0u32;
        let mut prev_sum = 0u32;
        for i in 0..ADLER_CHUNK {
            sum += lane[i];
            prev_sum += prev[i];
            weighted += (ADLER_CHUNK - i) as u32 * lane[i];
        }
        b += k * ADLER_CHUNK as u32 * a + ADLER_CHUNK as u32 * prev_sum + weighted;
        a += sum;

        for &x in chunks.remainder() {
            a += u32::from(x);
            b += a;
        }
        a %= MOD_ADLER;
        b %= MOD_ADLER;
    }
    (b << 16) | a
}

/// Number of times `needle` occurs in `haystack`.
pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
    // Count into u8 lanes (vectorizes as compare + subtract), flushing to the
    // wide total before any lane can overflow.
    const LANES: usize = 32;
    const BLOCK: usize = LANES * 255;

    let mut total = 0usize;
    let mut blocks = haystack.chunks_exact(BLOCK);
    for block in &mut blocks {
        let mut acc = [0u8; LANES];
        for chunk in block.chunks_exact(LANES) {
            for (lane, &x) in acc.iter_mut().zip(chunk) {
                *lane += u8::from(x == needle);
            }
        }
        total += acc.iter().map(|&c| c as usize).sum::<usize>();
    }

    let rest = blocks.remainder();
    let mut acc = [0u8; LANES];
    let mut chunks = rest.chunks_exact(LANES);
    for chunk in &mut chunks {
        for (lane, &x) in acc.iter_mut().zip(chunk) {
            *lane += u8::from(x == needle);
        }
    }
    total += acc.iter().map(|&c| c as usize).sum::<usize>();
    total += chunks.remainder().iter().filter(|&&x| x == needle).count();
    total
}

/// Index of the first position where `a` and `b` differ, comparing up to the shorter length.
/// If one is a prefix of the other and the lengths differ, returns the shorter length.
/// Returns `None` if they are equal.
pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    let (xs, ys) = (&a[..n], &b[..n]);

    // Scan 32 bytes at a time: OR together the XOR of four u64 words so the
    // common "all equal" case is one branch per 32 bytes.
    const BLOCK: usize = 32;
    let mut off = 0;
    let mut bx = xs.chunks_exact(BLOCK);
    let mut by = ys.chunks_exact(BLOCK);
    for (x, y) in (&mut bx).zip(&mut by) {
        let mut any = 0u64;
        for k in 0..BLOCK / 8 {
            any |= load(x, k * 8) ^ load(y, k * 8);
        }
        if any != 0 {
            for k in 0..BLOCK / 8 {
                let diff = load(x, k * 8) ^ load(y, k * 8);
                if diff != 0 {
                    // Little-endian load: lowest set bit is in the earliest byte.
                    return Some(off + k * 8 + (diff.trailing_zeros() / 8) as usize);
                }
            }
        }
        off += BLOCK;
    }

    let mut wx = bx.remainder().chunks_exact(8);
    let mut wy = by.remainder().chunks_exact(8);
    for (x, y) in (&mut wx).zip(&mut wy) {
        let diff = load(x, 0) ^ load(y, 0);
        if diff != 0 {
            return Some(off + (diff.trailing_zeros() / 8) as usize);
        }
        off += 8;
    }
    for (x, y) in wx.remainder().iter().zip(wy.remainder()) {
        if x != y {
            return Some(off);
        }
        off += 1;
    }

    if a.len() == b.len() { None } else { Some(n) }
}

#[inline(always)]
fn load(s: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(s[i..i + 8].try_into().unwrap())
}
