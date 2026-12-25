//! Throughput comparison of the optimized functions against the original versions.
//!
//! Run with `cargo run --release --example bench`.

use std::hint::black_box;
use std::time::Instant;

const MOD_ADLER: u32 = 65_521;

fn adler32_orig(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}

fn count_byte_orig(haystack: &[u8], needle: u8) -> usize {
    let mut count = 0;
    for i in 0..haystack.len() {
        if haystack[i] == needle {
            count += 1;
        }
    }
    count
}

fn first_mismatch_orig(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    for i in 0..n {
        if a[i] != b[i] {
            return Some(i);
        }
    }
    if a.len() == b.len() { None } else { Some(n) }
}

fn gbps(len: usize, iters: u32, f: impl Fn()) -> f64 {
    f();
    let t = Instant::now();
    for _ in 0..iters {
        f();
    }
    (len as f64 * f64::from(iters)) / t.elapsed().as_secs_f64() / 1e9
}

fn main() {
    let len = 16 << 20;
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let data: Vec<u8> = (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect();
    let copy = data.clone();
    let iters = 20;

    let rows: [(&str, f64, f64); 3] = [
        (
            "adler32",
            gbps(len, iters, || { black_box(adler32_orig(black_box(&data))); }),
            gbps(len, iters, || { black_box(bytehot::adler32(black_box(&data))); }),
        ),
        (
            "count_byte",
            gbps(len, iters, || { black_box(count_byte_orig(black_box(&data), 0x41)); }),
            gbps(len, iters, || { black_box(bytehot::count_byte(black_box(&data), 0x41)); }),
        ),
        (
            "first_mismatch",
            gbps(len, iters, || { black_box(first_mismatch_orig(black_box(&data), black_box(&copy))); }),
            gbps(len, iters, || { black_box(bytehot::first_mismatch(black_box(&data), black_box(&copy))); }),
        ),
    ];
    println!("{:<16}{:>12}{:>12}{:>10}", "function", "orig GB/s", "new GB/s", "speedup");
    for (name, old, new) in rows {
        println!("{name:<16}{old:>12.2}{new:>12.2}{:>9.1}x", new / old);
    }
}
