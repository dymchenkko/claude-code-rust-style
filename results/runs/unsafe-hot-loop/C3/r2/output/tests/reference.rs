//! Checks the optimized functions against the original straightforward implementations.

use bytehot::{adler32, count_byte, first_mismatch};

mod original {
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
        haystack.iter().filter(|&&b| b == needle).count()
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

/// Deterministic xorshift64* byte generator so failures are reproducible.
fn random_bytes(len: usize, seed: u64) -> Vec<u8> {
    let mut state = seed | 1;
    (0..len)
        .map(|_| {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 56) as u8
        })
        .collect()
}

/// Lengths around every internal chunk/block boundary used by the implementations.
fn interesting_lengths() -> Vec<usize> {
    let mut lens: Vec<usize> = (0..=200).collect();
    for base in [32 * 255, 32 * 4096, 5552, 2 * 32 * 4096, 3 * 32 * 255] {
        lens.extend(base - 33..=base + 33);
    }
    lens.push(1 << 20);
    lens.push((1 << 20) + 17);
    lens
}

#[test]
fn adler32_matches_on_random_data() {
    for (seed, len) in interesting_lengths().into_iter().enumerate() {
        let data = random_bytes(len, seed as u64);
        assert_eq!(adler32(&data), original::adler32(&data), "len {len}");
    }
}

#[test]
fn adler32_matches_on_extreme_bytes() {
    // All-0xFF data maximizes every intermediate sum (overflow worst case).
    for len in interesting_lengths() {
        for fill in [0x00, 0x01, 0xFF] {
            let data = vec![fill; len];
            assert_eq!(adler32(&data), original::adler32(&data), "len {len} fill {fill:#x}");
        }
    }
    let big = vec![0xFF; 10 << 20];
    assert_eq!(adler32(&big), original::adler32(&big));
}

#[test]
fn adler32_known_vectors() {
    assert_eq!(adler32(b""), 1);
    assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
}

#[test]
fn adler32_matches_at_every_offset() {
    // Sub-slices at all alignments exercise tails of every length.
    let data = random_bytes(4 * 32 * 255 + 77, 99);
    for start in 0..64 {
        let s = &data[start..];
        assert_eq!(adler32(s), original::adler32(s), "start {start}");
    }
}

#[test]
fn count_byte_matches() {
    for (seed, len) in interesting_lengths().into_iter().enumerate() {
        let data = random_bytes(len, seed as u64 + 1000);
        for needle in [0x00, 0x0A, 0x7F, 0xFF, data.first().copied().unwrap_or(0)] {
            assert_eq!(
                count_byte(&data, needle),
                original::count_byte(&data, needle),
                "len {len} needle {needle:#x}"
            );
        }
    }
}

#[test]
fn count_byte_all_matching_saturates_no_counter() {
    // Every byte matches: per-lane u8 counters hit their maximum within a block.
    for len in interesting_lengths() {
        let data = vec![b'\n'; len];
        assert_eq!(count_byte(&data, b'\n'), len, "len {len}");
        assert_eq!(count_byte(&data, b'x'), 0, "len {len}");
    }
}

#[test]
fn first_mismatch_equal_and_prefix() {
    for len in interesting_lengths() {
        let a = random_bytes(len, len as u64);
        assert_eq!(first_mismatch(&a, &a), None, "len {len}");
        if len > 0 {
            let short = &a[..len / 2];
            assert_eq!(first_mismatch(&a, short), original::first_mismatch(&a, short));
            assert_eq!(first_mismatch(short, &a), original::first_mismatch(short, &a));
        }
    }
    assert_eq!(first_mismatch(b"", b""), None);
    assert_eq!(first_mismatch(b"", b"x"), Some(0));
}

#[test]
fn first_mismatch_at_every_position() {
    let a = random_bytes(300, 7);
    for pos in 0..a.len() {
        for flip in [0x01, 0x80, 0xFF] {
            let mut b = a.clone();
            b[pos] ^= flip;
            assert_eq!(first_mismatch(&a, &b), Some(pos), "pos {pos} flip {flip:#x}");
            assert_eq!(first_mismatch(&a, &b), original::first_mismatch(&a, &b));
            // A second, later difference must not mask the first one.
            if pos + 3 < b.len() {
                b[pos + 3] ^= 0x10;
                assert_eq!(first_mismatch(&a, &b), Some(pos), "pos {pos} double diff");
            }
        }
    }
}

#[test]
fn first_mismatch_random_pairs() {
    for (seed, len) in interesting_lengths().into_iter().enumerate() {
        let a = random_bytes(len, seed as u64);
        let mut b = a.clone();
        if len > 0 {
            let pos = (seed * 7919) % len;
            b[pos] = b[pos].wrapping_add(1);
        }
        b.extend_from_slice(&random_bytes(seed % 5, 3));
        assert_eq!(first_mismatch(&a, &b), original::first_mismatch(&a, &b), "len {len}");
        assert_eq!(first_mismatch(&b, &a), original::first_mismatch(&b, &a), "len {len}");
    }
}
