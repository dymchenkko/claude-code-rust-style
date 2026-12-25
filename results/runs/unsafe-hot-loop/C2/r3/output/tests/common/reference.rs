//! Original, straightforward implementations kept verbatim as a correctness oracle.
//!
//! The optimized functions in `bytehot` must produce identical results to these
//! for every input.

#![allow(dead_code, reason = "each consumer uses a different subset")]
#![allow(
    clippy::needless_range_loop,
    reason = "kept verbatim from the original code"
)]

const MOD_ADLER: u32 = 65_521;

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
