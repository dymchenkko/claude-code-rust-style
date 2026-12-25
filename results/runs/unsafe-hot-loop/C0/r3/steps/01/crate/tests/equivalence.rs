//! Checks the optimized functions against the original straightforward implementations.

use bytehot::{adler32, count_byte, first_mismatch};

// Verbatim copies of the original implementations.
#[allow(clippy::needless_range_loop)]
mod reference {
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
}

/// Small deterministic PRNG (xorshift64*), so tests need no dependencies.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }
}

/// Lengths around every chunk/block boundary used by the implementations.
fn interesting_lengths() -> Vec<usize> {
    let mut v: Vec<usize> = (0..=300).collect();
    for base in [5504, 5536, 5552, 8160, 8192, 16320, 65536, 100_000] {
        for d in 0..=40 {
            v.push(base + d);
            v.push(base - d);
        }
    }
    v.sort_unstable();
    v.dedup();
    v
}

#[test]
fn adler32_known_vectors() {
    assert_eq!(adler32(b""), 1);
    assert_eq!(adler32(b"a"), 0x0062_0062);
    assert_eq!(adler32(b"abc"), 0x024d_0127);
    assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
}

#[test]
fn adler32_matches_reference() {
    let mut rng = Rng(0x1234_5678_9abc_def1);
    for len in interesting_lengths() {
        let data = rng.bytes(len);
        assert_eq!(adler32(&data), reference::adler32(&data), "random len {len}");
    }
}

#[test]
fn adler32_worst_case_overflow() {
    // All-0xFF input maximises the unreduced sums; exercises the NMAX bound.
    for len in [5551, 5552, 5553, 5536 * 3 + 17, 1 << 20] {
        let data = vec![0xFFu8; len];
        assert_eq!(adler32(&data), reference::adler32(&data), "0xFF len {len}");
    }
}

#[test]
fn count_byte_matches_reference() {
    let mut rng = Rng(0xdead_beef_cafe_f00d);
    for len in interesting_lengths() {
        let data = rng.bytes(len);
        for needle in [0u8, 7, 0xFF, data.first().copied().unwrap_or(1)] {
            assert_eq!(count_byte(&data, needle), reference::count_byte(&data, needle));
        }
        // Low-entropy data: many hits, stresses the u8 lane accumulators.
        let dense: Vec<u8> = data.iter().map(|x| x & 1).collect();
        for needle in [0u8, 1, 2] {
            assert_eq!(count_byte(&dense, needle), reference::count_byte(&dense, needle));
        }
    }
}

#[test]
fn count_byte_all_match() {
    for len in [255 * 32 - 1, 255 * 32, 255 * 32 + 1, 255 * 32 * 3 + 31, 1 << 20] {
        let data = vec![b'\n'; len];
        assert_eq!(count_byte(&data, b'\n'), len);
        assert_eq!(count_byte(&data, b'x'), 0);
    }
}

#[test]
fn first_mismatch_matches_reference() {
    let mut rng = Rng(0x0bad_c0de_1234_4321);
    for len in interesting_lengths().into_iter().filter(|&l| l <= 20_000) {
        let a = rng.bytes(len);

        // Equal.
        assert_eq!(first_mismatch(&a, &a), None);
        assert_eq!(first_mismatch(&a, &a.clone()), reference::first_mismatch(&a, &a));

        // Single difference at every position for short inputs, sampled for long ones.
        let positions: Vec<usize> = if len <= 300 {
            (0..len).collect()
        } else {
            (0..64).map(|_| rng.below(len)).chain([0, len - 1]).collect()
        };
        for p in positions {
            let mut b = a.clone();
            b[p] ^= 1 << rng.below(8);
            assert_eq!(first_mismatch(&a, &b), reference::first_mismatch(&a, &b), "len {len} pos {p}");
            assert_eq!(first_mismatch(&a, &b), Some(p));
            // A second, later difference must not affect the answer.
            if p + 1 < len {
                let q = p + 1 + rng.below(len - p - 1);
                b[q] ^= 0x80;
                assert_eq!(first_mismatch(&a, &b), Some(p));
            }
        }

        // Prefix / differing lengths, in both argument orders.
        for cut in [0, len / 2, len.saturating_sub(1), len] {
            let b = &a[..cut];
            assert_eq!(first_mismatch(&a, b), reference::first_mismatch(&a, b));
            assert_eq!(first_mismatch(b, &a), reference::first_mismatch(b, &a));
        }
        // Longer and different.
        let mut longer = a.clone();
        longer.extend_from_slice(&rng.bytes(5));
        if len > 0 {
            longer[len / 2] ^= 0xFF;
        }
        assert_eq!(first_mismatch(&a, &longer), reference::first_mismatch(&a, &longer));
        assert_eq!(first_mismatch(&longer, &a), reference::first_mismatch(&longer, &a));
    }
}

#[test]
fn first_mismatch_unaligned_subslices() {
    let mut rng = Rng(42);
    let base = rng.bytes(4096);
    for start_a in 0..9 {
        for start_b in 0..9 {
            let a = &base[start_a..];
            let mut owned = base[start_a..].to_vec();
            let p = rng.below(owned.len());
            owned[p] ^= 0x10;
            let mut buf = vec![0u8; start_b];
            buf.extend_from_slice(&owned);
            let b = &buf[start_b..];
            assert_eq!(first_mismatch(a, b), reference::first_mismatch(a, b));
        }
    }
}
