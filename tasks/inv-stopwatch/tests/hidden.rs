#[macro_use]
mod support;

use std::thread::sleep;
use std::time::Duration;

use stopwatch::Stopwatch;

#[test]
fn starts_stopped_and_empty() {
    let sw = v!(Stopwatch::new());
    assert!(!sw.is_running());
    assert_eq!(sw.elapsed(), Duration::ZERO);
}

#[test]
fn accumulates_runs() {
    let mut sw = v!(Stopwatch::new());
    let _ = sw.start();
    assert!(sw.is_running());
    sleep(Duration::from_millis(15));
    let first: Duration = v!(sw.stop());
    assert!(first >= Duration::from_millis(15));
    assert!(!sw.is_running());
    let _ = sw.start();
    sleep(Duration::from_millis(15));
    let second: Duration = v!(sw.stop());
    let total = sw.elapsed();
    assert_eq!(total, first + second);
}

#[test]
fn elapsed_includes_current_run() {
    let mut sw = v!(Stopwatch::new());
    let _ = sw.start();
    sleep(Duration::from_millis(10));
    assert!(sw.elapsed() >= Duration::from_millis(10));
}
