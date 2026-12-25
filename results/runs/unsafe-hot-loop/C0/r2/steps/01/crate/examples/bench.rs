//! Rough throughput comparison against the original implementations.
//! Run with: `cargo run --release --example bench`

#[path = "../tests/common/reference.rs"]
mod reference;

use std::hint::black_box;
use std::time::Instant;

fn time<R>(name: &str, bytes: usize, iters: u32, mut f: impl FnMut() -> R) -> f64 {
    black_box(f());
    let t = Instant::now();
    for _ in 0..iters {
        black_box(f());
    }
    let gbps = bytes as f64 * iters as f64 / t.elapsed().as_secs_f64() / 1e9;
    println!("{name:<28} {gbps:8.2} GB/s");
    gbps
}

fn main() {
    let len = 16 << 20;
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    let data: Vec<u8> = (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect();
    let other = data.clone();
    let iters = 20;

    for (name, old, new) in [
        (
            "adler32",
            time("adler32 (orig)", len, iters, || {
                reference::adler32(black_box(&data))
            }),
            time("adler32 (new)", len, iters, || {
                bytehot::adler32(black_box(&data))
            }),
        ),
        (
            "count_byte",
            time("count_byte (orig)", len, iters, || {
                reference::count_byte(black_box(&data), b'\n')
            }),
            time("count_byte (new)", len, iters, || {
                bytehot::count_byte(black_box(&data), b'\n')
            }),
        ),
        (
            "first_mismatch",
            time("first_mismatch (orig)", len, iters, || {
                reference::first_mismatch(black_box(&data), black_box(&other))
            }),
            time("first_mismatch (new)", len, iters, || {
                bytehot::first_mismatch(black_box(&data), black_box(&other))
            }),
        ),
    ] {
        println!("  -> {name}: {:.1}x\n", new / old);
    }
}
