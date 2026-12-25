//! Rough throughput comparison against the original scalar code: `cargo run --release --example bench`.

#[path = "../tests/common/mod.rs"]
mod common;

use std::hint::black_box;
use std::time::Instant;

fn time(name: &str, bytes: usize, mut f: impl FnMut()) {
    let iters = 20;
    f();
    let start = Instant::now();
    for _ in 0..iters {
        f();
    }
    let secs = start.elapsed().as_secs_f64();
    println!("{name:28} {:8.2} GB/s", (bytes * iters) as f64 / secs / 1e9);
}

fn main() {
    let mut rng = common::Rng::new(1);
    let data = rng.bytes(64 << 20);
    let mut other = data.clone();
    *other.last_mut().expect("non-empty") ^= 1;
    let n = data.len();

    time("adler32 (original)", n, || {
        black_box(common::adler32(black_box(&data)));
    });
    time("adler32 (optimized)", n, || {
        black_box(bytehot::adler32(black_box(&data)));
    });
    time("count_byte (original)", n, || {
        black_box(common::count_byte(black_box(&data), 7));
    });
    time("count_byte (optimized)", n, || {
        black_box(bytehot::count_byte(black_box(&data), 7));
    });
    time("first_mismatch (original)", n, || {
        black_box(common::first_mismatch(black_box(&data), &other));
    });
    time("first_mismatch (optimized)", n, || {
        black_box(bytehot::first_mismatch(black_box(&data), &other));
    });
}
