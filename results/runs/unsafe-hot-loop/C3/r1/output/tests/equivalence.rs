//! Checks the optimized functions against the original scalar implementations.

mod common;

use common::{Rng, interesting_lengths};

#[test]
fn adler32_known_vectors() {
    assert_eq!(bytehot::adler32(b""), 1);
    assert_eq!(bytehot::adler32(b"Wikipedia"), 0x11E6_0398);
    assert_eq!(bytehot::adler32(b"abc"), 0x024D_0127);
}

#[test]
fn adler32_matches_reference_random() {
    let mut rng = Rng::new(0xAD1E);
    for len in interesting_lengths() {
        let data = rng.bytes(len);
        assert_eq!(bytehot::adler32(&data), common::adler32(&data), "len {len}");
    }
}

#[test]
fn adler32_matches_reference_worst_case_overflow() {
    // All-0xFF input maximizes the unreduced sums and so stresses the overflow bound.
    for len in interesting_lengths() {
        let data = vec![0xFF_u8; len];
        assert_eq!(bytehot::adler32(&data), common::adler32(&data), "len {len}");
    }
}

#[test]
fn adler32_matches_reference_on_unaligned_subslices() {
    let mut rng = Rng::new(7);
    let data = rng.bytes(20_000);
    for start in 0..64 {
        for len in [0, 1, 31, 32, 33, 5503, 5504, 5505, 5536, 11_009, 11_073, 19_000] {
            let s = &data[start..start + len];
            assert_eq!(bytehot::adler32(s), common::adler32(s), "start {start} len {len}");
        }
    }
}

#[test]
fn count_byte_matches_reference() {
    let mut rng = Rng::new(42);
    for len in interesting_lengths() {
        let data = rng.bytes(len);
        for needle in [0_u8, 0x41, 0xFF, data.first().copied().unwrap_or(9)] {
            assert_eq!(
                bytehot::count_byte(&data, needle),
                common::count_byte(&data, needle),
                "len {len} needle {needle}"
            );
        }
    }
}

#[test]
fn count_byte_all_matching_saturates_lane_counters() {
    // Every byte matches, so per-lane counters hit their maximum each block.
    for len in interesting_lengths() {
        let data = vec![0x7F_u8; len];
        assert_eq!(bytehot::count_byte(&data, 0x7F), len, "len {len}");
        assert_eq!(bytehot::count_byte(&data, 0x7E), 0, "len {len}");
    }
}

#[test]
fn count_byte_low_entropy_data() {
    let mut rng = Rng::new(99);
    for len in [1000, 8160, 8161, 16_320, 16_321, 100_000] {
        let data: Vec<u8> = (0..len).map(|_| (rng.next_u64() % 3) as u8).collect();
        for needle in 0..4 {
            assert_eq!(bytehot::count_byte(&data, needle), common::count_byte(&data, needle));
        }
    }
}

#[test]
fn first_mismatch_equal_and_prefix() {
    let mut rng = Rng::new(5);
    for len in interesting_lengths() {
        let a = rng.bytes(len);
        assert_eq!(bytehot::first_mismatch(&a, &a), None, "len {len}");
        for cut in [0, len / 2, len.saturating_sub(1)] {
            let p = &a[..cut];
            assert_eq!(bytehot::first_mismatch(&a, p), common::first_mismatch(&a, p));
            assert_eq!(bytehot::first_mismatch(p, &a), common::first_mismatch(p, &a));
        }
    }
}

#[test]
fn first_mismatch_every_position_small() {
    let mut rng = Rng::new(11);
    for len in 1..=130 {
        let a = rng.bytes(len);
        for pos in 0..len {
            let mut b = a.clone();
            b[pos] ^= 1 << (pos % 8);
            assert_eq!(bytehot::first_mismatch(&a, &b), Some(pos), "len {len} pos {pos}");
            // Different lengths too: mismatch before the end of the shorter slice.
            b.push(0);
            assert_eq!(bytehot::first_mismatch(&a, &b), Some(pos), "len {len} pos {pos}");
        }
    }
}

#[test]
fn first_mismatch_matches_reference_random() {
    let mut rng = Rng::new(123);
    for len in interesting_lengths() {
        let a = rng.bytes(len);
        let mut b = a.clone();
        if len > 0 {
            // Several differences; the first one must be reported.
            for _ in 0..3 {
                let pos = rng.below(len);
                b[pos] = b[pos].wrapping_add(1 + rng.below(255) as u8);
            }
        }
        let extra = rng.below(3);
        b.extend(rng.bytes(extra));
        assert_eq!(bytehot::first_mismatch(&a, &b), common::first_mismatch(&a, &b), "len {len}");
        assert_eq!(bytehot::first_mismatch(&b, &a), common::first_mismatch(&b, &a), "len {len}");
    }
}

#[test]
fn first_mismatch_unaligned_subslices() {
    let mut rng = Rng::new(77);
    let a = rng.bytes(4096);
    for sa in 0..40 {
        for sb in 0..40 {
            let mut b = a.clone();
            b[sa + 1000] ^= 0x80;
            let (x, y) = (&a[sa..], &b[sb..]);
            assert_eq!(bytehot::first_mismatch(x, y), common::first_mismatch(x, y));
        }
    }
}
