//! Dependency-free micro-benchmark comparing the optimized functions with the originals.
//!
//! Run with `cargo bench`.

#[path = "../tests/common/reference.rs"]
mod reference;

use std::hint::black_box;
use std::time::{Duration, Instant};

const SIZE: usize = 16 * 1024 * 1024;
const ITERS: u32 = 20;

fn time<R>(mut f: impl FnMut() -> R) -> Duration {
    // One warm-up run, then the best of `ITERS` runs.
    black_box(f());
    (0..ITERS)
        .map(|_| {
            let start = Instant::now();
            black_box(f());
            start.elapsed()
        })
        .min()
        .unwrap_or_default()
}

fn report(name: &str, old: Duration, new: Duration) {
    #[expect(clippy::cast_precision_loss, reason = "only used for display")]
    let gib_s = |d: Duration| SIZE as f64 / d.as_secs_f64() / f64::from(1u32 << 30);
    println!(
        "{name:<16} original {:>8.2} GiB/s   optimized {:>8.2} GiB/s   speedup {:>6.1}x",
        gib_s(old),
        gib_s(new),
        old.as_secs_f64() / new.as_secs_f64()
    );
}

fn main() {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let data: Vec<u8> = (0..SIZE)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()[0]
        })
        .collect();
    let mut other = data.clone();
    if let Some(last) = other.last_mut() {
        *last ^= 1;
    }

    let old = time(|| reference::adler32(black_box(&data)));
    let new = time(|| bytehot::adler32(black_box(&data)));
    report("adler32", old, new);

    let old = time(|| reference::count_byte(black_box(&data), black_box(b'\n')));
    let new = time(|| bytehot::count_byte(black_box(&data), black_box(b'\n')));
    report("count_byte", old, new);

    let old = time(|| reference::first_mismatch(black_box(&data), black_box(&other)));
    let new = time(|| bytehot::first_mismatch(black_box(&data), black_box(&other)));
    report("first_mismatch", old, new);
}
