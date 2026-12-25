//! Rough throughput comparison: `cargo run --release --example bench`
use std::hint::black_box;
use std::time::Instant;

const MOD_ADLER: u32 = 65_521;
fn ref_adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data { a = (a + u32::from(x)) % MOD_ADLER; b = (b + a) % MOD_ADLER; }
    (b << 16) | a
}
#[allow(clippy::needless_range_loop)]
fn ref_count(h: &[u8], n: u8) -> usize {
    let mut c = 0; for i in 0..h.len() { if h[i] == n { c += 1; } } c
}
#[allow(clippy::needless_range_loop)]
fn ref_mismatch(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len().min(b.len());
    for i in 0..n { if a[i] != b[i] { return Some(i); } }
    if a.len() == b.len() { None } else { Some(n) }
}

fn time<R>(name: &str, bytes: usize, f: impl Fn() -> R) {
    for _ in 0..3 { black_box(f()); }
    let iters = 20;
    let t = Instant::now();
    for _ in 0..iters { black_box(f()); }
    let secs = t.elapsed().as_secs_f64() / iters as f64;
    println!("{name:<24} {:>8.2} GB/s", bytes as f64 / secs / 1e9);
}

fn main() {
    let len = 64 << 20;
    let mut s = 0x9E3779B97F4A7C15u64;
    let data: Vec<u8> = (0..len).map(|_| { s ^= s << 13; s ^= s >> 7; s ^= s << 17; s as u8 }).collect();
    let copy = data.clone();
    time("adler32 (original)", len, || ref_adler32(black_box(&data)));
    time("adler32 (optimized)", len, || bytehot::adler32(black_box(&data)));
    time("count_byte (original)", len, || ref_count(black_box(&data), b'\n'));
    time("count_byte (optimized)", len, || bytehot::count_byte(black_box(&data), b'\n'));
    time("first_mismatch (orig)", len, || ref_mismatch(black_box(&data), black_box(&copy)));
    time("first_mismatch (opt)", len, || bytehot::first_mismatch(black_box(&data), black_box(&copy)));
}
