//! Rough throughput benchmark: `cargo run --release --example bench`
#![allow(clippy::needless_range_loop)]
use std::hint::black_box;
use std::time::Instant;

fn adler32_ref(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data { a = (a + u32::from(x)) % 65_521; b = (b + a) % 65_521; }
    (b << 16) | a
}
fn count_byte_ref(h: &[u8], n: u8) -> usize {
    let mut c = 0; for i in 0..h.len() { if h[i] == n { c += 1; } } c
}
fn first_mismatch_ref(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    for i in 0..n { if a[i] != b[i] { return Some(i); } }
    if a.len() == b.len() { None } else { Some(n) }
}

fn gbps(name: &str, bytes: usize, iters: u32, mut f: impl FnMut()) {
    f();
    let t = Instant::now();
    for _ in 0..iters { f(); }
    let s = t.elapsed().as_secs_f64();
    println!("{name:<24} {:>8.2} GB/s", bytes as f64 * iters as f64 / s / 1e9);
}

fn main() {
    let n = 16 << 20;
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let data: Vec<u8> = (0..n).map(|_| { s ^= s << 13; s ^= s >> 7; s ^= s << 17; s as u8 }).collect();
    let copy = data.clone();
    let it = 20;
    gbps("adler32 (old)", n, it, || { black_box(adler32_ref(black_box(&data))); });
    gbps("adler32 (new)", n, it, || { black_box(bytehot::adler32(black_box(&data))); });
    gbps("count_byte (old)", n, it, || { black_box(count_byte_ref(black_box(&data), b'\n')); });
    gbps("count_byte (new)", n, it, || { black_box(bytehot::count_byte(black_box(&data), b'\n')); });
    gbps("first_mismatch (old)", n, it, || { black_box(first_mismatch_ref(black_box(&data), black_box(&copy))); });
    gbps("first_mismatch (new)", n, it, || { black_box(bytehot::first_mismatch(black_box(&data), black_box(&copy))); });
}
