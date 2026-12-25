//! Checks that the optimized functions match the original scalar versions.

mod common;

use common::{Rng, edge_lengths};

#[test]
fn adler32_matches_reference_random() {
    let mut rng = Rng::new(0xAD1E_u64);
    for len in edge_lengths() {
        let data = rng.bytes(len);
        assert_eq!(bytehot::adler32(&data), common::adler32(&data), "len {len}");
    }
}

#[test]
fn adler32_matches_reference_saturated() {
    // All-0xFF input maximizes every internal accumulator, exercising overflow bounds.
    for len in edge_lengths()
        .into_iter()
        .chain([1 << 20, 3 * 4096 * 32 + 17])
    {
        let data = vec![0xFF_u8; len];
        assert_eq!(bytehot::adler32(&data), common::adler32(&data), "len {len}");
    }
}

#[test]
fn adler32_known_vectors() {
    assert_eq!(bytehot::adler32(b""), 1);
    assert_eq!(bytehot::adler32(b"Wikipedia"), 0x11E6_0398);
}

#[test]
fn count_byte_matches_reference() {
    let mut rng = Rng::new(7);
    for len in edge_lengths() {
        // Small alphabet so needles are frequent; also covers all-match lanes.
        let data: Vec<u8> = rng.bytes(len).into_iter().map(|b| b % 4).collect();
        for needle in [0, 3, 200] {
            assert_eq!(
                bytehot::count_byte(&data, needle),
                common::count_byte(&data, needle),
                "len {len}, needle {needle}"
            );
        }
    }
}

#[test]
fn count_byte_all_matching() {
    // Every byte matches: per-lane u8 counters hit their 255 limit exactly.
    for len in edge_lengths() {
        let data = vec![9_u8; len];
        assert_eq!(bytehot::count_byte(&data, 9), len);
    }
}

#[test]
fn first_mismatch_matches_reference() {
    let mut rng = Rng::new(42);
    for len in edge_lengths().into_iter().filter(|&l| l <= 10_000) {
        let a = rng.bytes(len);
        assert_eq!(
            bytehot::first_mismatch(&a, &a),
            common::first_mismatch(&a, &a)
        );
        // Every mismatch position, with single-bit and full-byte differences.
        for pos in 0..len {
            for flip in [0x01_u8, 0x80, 0xFF] {
                let mut b = a.clone();
                b[pos] ^= flip;
                assert_eq!(
                    bytehot::first_mismatch(&a, &b),
                    common::first_mismatch(&a, &b),
                    "len {len}, pos {pos}"
                );
            }
        }
    }
}

#[test]
fn first_mismatch_differing_lengths() {
    let mut rng = Rng::new(99);
    for _ in 0..2_000 {
        let la = rng.below(300);
        let lb = rng.below(300);
        let a = rng.bytes(la);
        let mut b = a[..la.min(lb)].to_vec();
        b.extend(rng.bytes(lb - b.len()));
        if rng.below(2) == 0 && !b.is_empty() {
            let p = rng.below(b.len());
            b[p] = b[p].wrapping_add(1);
        }
        assert_eq!(
            bytehot::first_mismatch(&a, &b),
            common::first_mismatch(&a, &b)
        );
        assert_eq!(
            bytehot::first_mismatch(&b, &a),
            common::first_mismatch(&b, &a)
        );
    }
}
