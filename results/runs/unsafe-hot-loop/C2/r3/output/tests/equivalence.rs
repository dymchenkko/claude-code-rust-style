//! Checks that the optimized functions return exactly what the original
//! byte-at-a-time implementations (in `common/reference.rs`) return.
//!
//! Inputs focus on the places where the optimized code changes behavior:
//! block and chunk boundaries, unaligned starts, maximal byte values (overflow
//! bounds), and saturated lane counters.

mod common;

use common::reference;

/// Small deterministic PRNG (xorshift64) so the tests need no dependencies.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next_u64().to_le_bytes()[0]).collect()
    }

    /// Bytes drawn from a tiny alphabet so that matches are frequent.
    fn sparse_bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len)
            .map(|_| self.next_u64().to_le_bytes()[0] % 4)
            .collect()
    }
}

/// Lengths covering every remainder around the internal block (32/64),
/// Adler chunk (5536), and count flush (64 * 255) boundaries.
fn interesting_lengths() -> Vec<usize> {
    let mut lengths: Vec<usize> = (0..=300).collect();
    for boundary in [5536_usize, 5552, 64 * 255, 2 * 5536, 3 * 64 * 255, 100_000] {
        lengths.extend(boundary.saturating_sub(70)..boundary + 70);
    }
    lengths
}

#[test]
fn adler32_matches_reference_on_random_data() {
    let mut rng = Rng(0x1234_5678_9ABC_DEF1);
    let data = rng.bytes(200_000);
    for len in interesting_lengths() {
        for start in [0, 1, 3, 7] {
            let slice = &data[start..start + len];
            assert_eq!(
                bytehot::adler32(slice),
                reference::adler32(slice),
                "len={len} start={start}"
            );
        }
    }
}

#[test]
fn adler32_matches_reference_on_worst_case_bytes() {
    // All 0xFF maximizes the accumulators and therefore exercises the
    // no-overflow bounds between modulo reductions.
    let ones = vec![0xFF_u8; 1 << 20];
    for len in interesting_lengths().into_iter().chain([ones.len()]) {
        let slice = &ones[..len];
        assert_eq!(
            bytehot::adler32(slice),
            reference::adler32(slice),
            "len={len}"
        );
    }
    let zeros = vec![0_u8; 50_000];
    assert_eq!(bytehot::adler32(&zeros), reference::adler32(&zeros));
}

#[test]
fn adler32_matches_known_values() {
    assert_eq!(bytehot::adler32(b""), 1);
    assert_eq!(bytehot::adler32(b"a"), 0x0062_0062);
    assert_eq!(bytehot::adler32(b"Wikipedia"), 0x11E6_0398);
}

#[test]
fn count_byte_matches_reference_on_random_data() {
    let mut rng = Rng(0xDEAD_BEEF_CAFE_F00D);
    let data = rng.sparse_bytes(200_000);
    for len in interesting_lengths() {
        for start in [0, 1, 5] {
            let slice = &data[start..start + len];
            for needle in [0, 1, 3, 4, 255] {
                assert_eq!(
                    bytehot::count_byte(slice, needle),
                    reference::count_byte(slice, needle),
                    "len={len} start={start} needle={needle}"
                );
            }
        }
    }
}

#[test]
fn count_byte_matches_reference_when_every_byte_matches() {
    // Every lane counter hits its maximum before each flush.
    let data = vec![b'\n'; 101_000];
    for len in interesting_lengths().into_iter().chain([data.len()]) {
        let slice = &data[..len];
        assert_eq!(
            bytehot::count_byte(slice, b'\n'),
            reference::count_byte(slice, b'\n'),
            "len={len}"
        );
        assert_eq!(bytehot::count_byte(slice, b'x'), 0, "len={len}");
    }
}

#[test]
fn first_mismatch_matches_reference_for_every_mismatch_position() {
    let mut rng = Rng(0x0F0F_1234_ABCD_0001);
    for len in (0..=200).chain([1000, 5536, 4097]) {
        let a = rng.bytes(len);
        assert_eq!(
            bytehot::first_mismatch(&a, &a),
            reference::first_mismatch(&a, &a)
        );
        for pos in 0..len {
            for flip in [0x01, 0x80, 0xFF] {
                let mut b = a.clone();
                b[pos] ^= flip;
                assert_eq!(
                    bytehot::first_mismatch(&a, &b),
                    reference::first_mismatch(&a, &b),
                    "len={len} pos={pos} flip={flip:#x}"
                );
                // A second, later difference must not change the answer.
                if pos + 9 < len {
                    b[pos + 9] ^= 0x10;
                    assert_eq!(
                        bytehot::first_mismatch(&a, &b),
                        reference::first_mismatch(&a, &b)
                    );
                }
            }
        }
    }
}

#[test]
fn first_mismatch_matches_reference_for_unequal_lengths() {
    let mut rng = Rng(0x5555_AAAA_1234_9876);
    let base = rng.bytes(500);
    for len_a in (0..=100).chain([255, 256, 257, 500]) {
        for len_b in [0, 1, 31, 32, 33, 64, 99, 100, 257, 500] {
            let (a, b) = (&base[..len_a], &base[..len_b]);
            assert_eq!(
                bytehot::first_mismatch(a, b),
                reference::first_mismatch(a, b),
                "{len_a} vs {len_b}"
            );
            assert_eq!(
                bytehot::first_mismatch(b, a),
                reference::first_mismatch(b, a),
                "{len_b} vs {len_a}"
            );

            // Shared prefix differs somewhere before the shorter end.
            let n = len_a.min(len_b);
            if n > 0 {
                let mut changed = b.to_vec();
                changed[n / 2] ^= 0x42;
                assert_eq!(
                    bytehot::first_mismatch(a, &changed),
                    reference::first_mismatch(a, &changed)
                );
            }
        }
    }
}

#[test]
fn first_mismatch_matches_reference_on_unaligned_slices() {
    let mut rng = Rng(0x7777_0000_FFFF_3333);
    let a = rng.bytes(4096);
    let mut b = a.clone();
    b[3000] ^= 1;
    for start_a in 0..9 {
        for start_b in 0..9 {
            let (x, y) = (&a[start_a..], &b[start_b..]);
            assert_eq!(
                bytehot::first_mismatch(x, y),
                reference::first_mismatch(x, y),
                "{start_a} {start_b}"
            );
        }
        let (x, y) = (&a[start_a..], &b[start_a..]);
        assert_eq!(bytehot::first_mismatch(x, y), Some(3000 - start_a));
    }
}
