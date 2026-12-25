//! Checks that the optimized functions in `bytehot` match the original implementations
//! (kept verbatim in `tests/common/reference.rs`) on a wide range of inputs, with extra
//! attention to the block/chunk boundaries used by the optimized code.

#[path = "common/reference.rs"]
mod reference;

/// Small deterministic PRNG (xorshift64*), so the tests need no dependencies.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }
    /// Bytes drawn from a tiny alphabet, so `count_byte` gets dense matches.
    fn sparse_bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| (self.next() % 3) as u8).collect()
    }
}

const ADLER_CHUNK: usize = 64 * 4096;
const COUNT_BATCH: usize = 32 * 255;

/// Lengths covering every small size plus both sides of each internal boundary.
fn interesting_lengths() -> Vec<usize> {
    let mut v: Vec<usize> = (0..=300).collect();
    for base in [
        64,
        128,
        1024,
        5552,
        COUNT_BATCH,
        2 * COUNT_BATCH,
        ADLER_CHUNK,
        2 * ADLER_CHUNK,
        3 * ADLER_CHUNK,
    ] {
        for d in -40i64..=40 {
            let len = base as i64 + d;
            if len >= 0 {
                v.push(len as usize);
            }
        }
    }
    v.push(1_000_003);
    v.sort_unstable();
    v.dedup();
    v
}

#[test]
fn adler32_matches_reference_random() {
    let mut rng = Rng(0x1234_5678_9ABC_DEF0);
    for len in interesting_lengths() {
        let data = rng.bytes(len);
        assert_eq!(
            bytehot::adler32(&data),
            reference::adler32(&data),
            "len {len}"
        );
    }
}

#[test]
fn adler32_matches_reference_extreme_bytes() {
    // All-0xFF maximizes every accumulator (overflow worst case); all-zero is the minimum.
    for fill in [0x00u8, 0x01, 0x7F, 0xFF] {
        for len in interesting_lengths() {
            let data = vec![fill; len];
            assert_eq!(
                bytehot::adler32(&data),
                reference::adler32(&data),
                "fill {fill:#x}, len {len}"
            );
        }
    }
}

#[test]
fn adler32_matches_reference_on_unaligned_subslices() {
    let mut rng = Rng(42);
    let data = rng.bytes(ADLER_CHUNK + 1000);
    for start in 0..40 {
        let s = &data[start..];
        assert_eq!(bytehot::adler32(s), reference::adler32(s), "start {start}");
    }
}

#[test]
fn adler32_known_vectors() {
    assert_eq!(bytehot::adler32(b""), 1);
    assert_eq!(bytehot::adler32(b"Wikipedia"), 0x11E6_0398);
}

#[test]
fn count_byte_matches_reference() {
    let mut rng = Rng(0xDEAD_BEEF);
    for len in interesting_lengths() {
        let random = rng.bytes(len);
        let sparse = rng.sparse_bytes(len);
        for needle in [0u8, 1, 2, 0x80, 0xFF] {
            assert_eq!(
                bytehot::count_byte(&random, needle),
                reference::count_byte(&random, needle),
                "random len {len}, needle {needle}"
            );
            assert_eq!(
                bytehot::count_byte(&sparse, needle),
                reference::count_byte(&sparse, needle),
                "sparse len {len}, needle {needle}"
            );
        }
    }
}

#[test]
fn count_byte_all_matching() {
    // Every byte matches: stresses the per-lane u8 counters right at their 255 limit.
    for len in interesting_lengths() {
        let data = vec![7u8; len];
        assert_eq!(bytehot::count_byte(&data, 7), len);
        assert_eq!(
            bytehot::count_byte(&data, 7),
            reference::count_byte(&data, 7)
        );
        assert_eq!(bytehot::count_byte(&data, 8), 0);
    }
}

#[test]
fn first_mismatch_equal_and_prefix() {
    let mut rng = Rng(7);
    for len in interesting_lengths().into_iter().filter(|&l| l <= 20_000) {
        let a = rng.bytes(len);
        assert_eq!(bytehot::first_mismatch(&a, &a), None);
        assert_eq!(
            bytehot::first_mismatch(&a, &a),
            reference::first_mismatch(&a, &a)
        );
        for cut in [0, len / 2, len.saturating_sub(1)] {
            let p = &a[..cut];
            assert_eq!(
                bytehot::first_mismatch(&a, p),
                reference::first_mismatch(&a, p)
            );
            assert_eq!(
                bytehot::first_mismatch(p, &a),
                reference::first_mismatch(p, &a)
            );
        }
    }
}

#[test]
fn first_mismatch_every_position() {
    // A single differing byte at every position of a buffer spanning several blocks,
    // with every bit pattern of difference exercised across positions.
    let mut rng = Rng(99);
    let a = rng.bytes(300);
    for pos in 0..a.len() {
        let mut b = a.clone();
        b[pos] ^= 1 << (pos % 8);
        for (x, y) in [(&a[..], &b[..]), (&b[..], &a[..])] {
            assert_eq!(bytehot::first_mismatch(x, y), Some(pos));
            assert_eq!(
                bytehot::first_mismatch(x, y),
                reference::first_mismatch(x, y)
            );
            // Also with unequal lengths, where the mismatch precedes the shorter end.
            let short = &y[..pos + 1 + (a.len() - pos - 1) / 2];
            assert_eq!(
                bytehot::first_mismatch(x, short),
                reference::first_mismatch(x, short)
            );
        }
    }
}

#[test]
fn first_mismatch_random_pairs() {
    let mut rng = Rng(0xFEED);
    for len in interesting_lengths() {
        let a = rng.bytes(len);
        let mut b = a.clone();
        // Several differences; only the first one counts.
        for _ in 0..3 {
            if len > 0 {
                let p = (rng.next() as usize) % len;
                b[p] = b[p].wrapping_add(1 + (rng.next() % 255) as u8);
            }
        }
        let extra = (rng.next() % 3) as usize;
        let mut b_long = b.clone();
        b_long.extend(std::iter::repeat_n(0xAB, extra));
        assert_eq!(
            bytehot::first_mismatch(&a, &b_long),
            reference::first_mismatch(&a, &b_long),
            "len {len}"
        );
        assert_eq!(
            bytehot::first_mismatch(&b_long, &a),
            reference::first_mismatch(&b_long, &a),
            "len {len}"
        );
    }
}
