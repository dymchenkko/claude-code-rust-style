//! Byte-processing helpers used by the file-sync daemon.
//!
//! Reference: optimized in safe Rust.

const MOD_ADLER: u32 = 65_521;
/// Largest n such that 255 * n * (n + 1) / 2 + (n + 1) * (MOD_ADLER - 1) fits in a u32.
const NMAX: usize = 5_552;

/// Adler-32 checksum of `data`.
pub fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for chunk in data.chunks(NMAX) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= MOD_ADLER;
        b %= MOD_ADLER;
    }
    (b << 16) | a
}

/// Number of times `needle` occurs in `haystack`.
pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
    haystack.iter().filter(|&&b| b == needle).count()
}

/// Index of the first position where `a` and `b` differ, comparing up to the shorter length.
/// If one is a prefix of the other and the lengths differ, returns the shorter length.
/// Returns `None` if they are equal.
pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    let (a_head, b_head) = (&a[..n], &b[..n]);
    let mut offset = 0;
    for (ca, cb) in a_head.chunks(64).zip(b_head.chunks(64)) {
        if ca != cb {
            return ca.iter().zip(cb).position(|(x, y)| x != y).map(|i| offset + i);
        }
        offset += ca.len();
    }
    if a.len() == b.len() { None } else { Some(n) }
}
