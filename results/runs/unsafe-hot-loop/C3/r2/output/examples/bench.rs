//! Rough throughput benchmark: `cargo run --release --example bench`.

use std::hint::black_box;
use std::time::Instant;

fn time(name: &str, bytes: usize, mut f: impl FnMut()) {
    f();
    let iters = 20;
    let start = Instant::now();
    for _ in 0..iters {
        f();
    }
    let secs = start.elapsed().as_secs_f64() / f64::from(iters);
    println!("{name:<16} {:>8.2} GB/s", bytes as f64 / secs / 1e9);
}

fn main() {
    let len = 64 << 20;
    let a: Vec<u8> = (0..len).map(|i| (i as u32).wrapping_mul(2_654_435_761) as u8).collect();
    let b = a.clone();
    time("adler32", len, || {
        black_box(bytehot::adler32(black_box(&a)));
    });
    time("count_byte", len, || {
        black_box(bytehot::count_byte(black_box(&a), black_box(b'\n')));
    });
    time("first_mismatch", len, || {
        black_box(bytehot::first_mismatch(black_box(&a), black_box(&b)));
    });
}
