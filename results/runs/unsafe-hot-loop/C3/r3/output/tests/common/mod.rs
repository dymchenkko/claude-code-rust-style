//! Original scalar implementations, used as the ground-truth reference.

#![allow(dead_code, reason = "each test binary uses a subset")]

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

/// Deterministic xorshift64* generator so failures are reproducible.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    pub fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next_u64() as u8).collect()
    }
}

/// Lengths that straddle the 32-byte lane width and the internal block sizes.
pub fn edge_lengths() -> Vec<usize> {
    let mut v: Vec<usize> = (0..=100).collect();
    for base in [255 * 32, 4096 * 32, 2 * 4096 * 32, 5552, 65_521] {
        for d in [-33_i64, -32, -31, -1, 0, 1, 31, 32, 33] {
            v.push((base as i64 + d) as usize);
        }
    }
    v
}
