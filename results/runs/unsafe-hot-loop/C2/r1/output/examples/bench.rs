//! Rough throughput comparison against the original byte-at-a-time
//! implementations. Run with `cargo run --release --example bench`.

use std::hint::black_box;
use std::time::Instant;

const MOD_ADLER: u32 = 65_521;

fn adler32_naive(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}

#[expect(
    clippy::needless_range_loop,
    reason = "verbatim original implementation"
)]
fn count_byte_naive(haystack: &[u8], needle: u8) -> usize {
    let mut count = 0;
    for i in 0..haystack.len() {
        if haystack[i] == needle {
            count += 1;
        }
    }
    count
}

fn first_mismatch_naive(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    for i in 0..n {
        if a[i] != b[i] {
            return Some(i);
        }
    }
    if a.len() == b.len() { None } else { Some(n) }
}

fn time<R>(name: &str, bytes: usize, iters: u32, mut f: impl FnMut() -> R) {
    black_box(f());
    let start = Instant::now();
    for _ in 0..iters {
        black_box(f());
    }
    let secs = start.elapsed().as_secs_f64();
    #[expect(clippy::cast_precision_loss, reason = "approximate throughput only")]
    let gbps = bytes as f64 * f64::from(iters) / secs / 1e9;
    println!("{name:<24} {gbps:>8.2} GB/s");
}

fn main() {
    const LEN: usize = 16 << 20;
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let data: Vec<u8> = (0..LEN)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()[0]
        })
        .collect();
    let mut other = data.clone();
    *other.last_mut().unwrap() ^= 1;

    let it = 20;
    time("adler32 naive", LEN, it, || adler32_naive(black_box(&data)));
    time("adler32", LEN, it, || bytehot::adler32(black_box(&data)));
    time("count_byte naive", LEN, it, || {
        count_byte_naive(black_box(&data), b'x')
    });
    time("count_byte", LEN, it, || {
        bytehot::count_byte(black_box(&data), b'x')
    });
    time("first_mismatch naive", LEN, it, || {
        first_mismatch_naive(black_box(&data), black_box(&other))
    });
    time("first_mismatch", LEN, it, || {
        bytehot::first_mismatch(black_box(&data), black_box(&other))
    });
}
