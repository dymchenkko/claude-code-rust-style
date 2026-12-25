//! Original (unoptimized) implementations, kept verbatim as a reference oracle.
#![allow(clippy::needless_range_loop)]

#[allow(dead_code)]
const MOD_ADLER: u32 = 65_521;

/// Adler-32 checksum of `data`.
#[allow(dead_code)]
pub fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}

/// Number of times `needle` occurs in `haystack`.
#[allow(dead_code)]
pub fn count_byte(haystack: &[u8], needle: u8) -> usize {
    let mut count = 0;
    for i in 0..haystack.len() {
        if haystack[i] == needle {
            count += 1;
        }
    }
    count
}

/// Index of the first position where `a` and `b` differ, comparing up to the shorter length.
/// If one is a prefix of the other and the lengths differ, returns the shorter length.
/// Returns `None` if they are equal.
#[allow(dead_code)]
pub fn first_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    for i in 0..n {
        if a[i] != b[i] {
            return Some(i);
        }
    }
    if a.len() == b.len() { None } else { Some(n) }
}
