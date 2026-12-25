//! Original, straightforward implementations used as test oracles, plus a tiny PRNG.

#![allow(dead_code, reason = "each test binary uses a different subset")]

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
    haystack.iter().filter(|&&x| x == needle).count()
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

/// Lengths around every chunk/block boundary used by the optimized code.
pub fn interesting_lengths() -> Vec<usize> {
    let mut v: Vec<usize> = (0..=100).collect();
    for base in [256, 5504, 5536, 5552, 8160, 2 * 5504, 2 * 5536, 3 * 8160, 16_320, 3 * 16_320, 65_536, 1 << 20] {
        for d in 0..=40 {
            v.push(base + d);
            if base >= d {
                v.push(base - d);
            }
        }
    }
    v.sort_unstable();
    v.dedup();
    v
}
