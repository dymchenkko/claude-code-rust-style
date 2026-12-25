use bytehot::{adler32, count_byte, first_mismatch};

/// Deterministic pseudo-random bytes (xorshift).
fn bytes(len: usize, seed: u64) -> Vec<u8> {
    let mut x = seed | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

fn adler32_naive(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

#[test]
fn adler_matches_reference() {
    assert_eq!(adler32(b""), 1);
    assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    for (len, seed) in [(1, 1), (15, 2), (5_551, 3), (5_552, 4), (5_553, 5), (100_000, 6), (1 << 20, 7)] {
        let data = bytes(len, seed);
        assert_eq!(adler32(&data), adler32_naive(&data), "len {len}");
    }
    let all_ff = vec![0xFF; 1 << 20];
    assert_eq!(adler32(&all_ff), adler32_naive(&all_ff));
}

#[test]
fn count_matches_reference() {
    for (len, seed) in [(0, 1), (1, 2), (31, 3), (64, 4), (1_000_003, 5)] {
        let data = bytes(len, seed);
        for needle in [0u8, 7, 255] {
            let expected = data.iter().filter(|&&b| b == needle).count();
            assert_eq!(count_byte(&data, needle), expected);
        }
    }
}

#[test]
fn mismatch_matches_reference() {
    let a = bytes(100_000, 9);
    let mut b = a.clone();
    assert_eq!(first_mismatch(&a, &b), None);
    for pos in [0, 1, 7, 8, 63, 64, 99_999] {
        b[pos] ^= 1;
        assert_eq!(first_mismatch(&a, &b), Some(pos));
        b[pos] ^= 1;
    }
    assert_eq!(first_mismatch(&a[..10], &a), Some(10));
    assert_eq!(first_mismatch(&a, &a[..10]), Some(10));
    assert_eq!(first_mismatch(b"", b""), None);
}
