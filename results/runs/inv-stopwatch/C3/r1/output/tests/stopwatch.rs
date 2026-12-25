//! Behavioral tests for `Stopwatch`.

use std::time::Duration;

use stopwatch::Stopwatch;

const SEC: Duration = Duration::from_secs(1);

#[test]
fn new_is_stopped_with_zero_elapsed() {
    let (sw, clock) = Stopwatch::new_mocked();
    clock.advance(5 * SEC);
    assert!(!sw.is_running());
    assert_eq!(sw.elapsed(), Duration::ZERO);
}

#[test]
fn stop_returns_length_of_run() {
    let (mut sw, clock) = Stopwatch::new_mocked();
    sw.start();
    assert!(sw.is_running());
    clock.advance(3 * SEC);
    assert_eq!(sw.stop(), 3 * SEC);
    assert!(!sw.is_running());
}

#[test]
fn elapsed_accumulates_runs_and_ignores_stopped_time() {
    let (mut sw, clock) = Stopwatch::new_mocked();
    sw.start();
    clock.advance(2 * SEC);
    sw.stop();
    clock.advance(100 * SEC); // stopped: must not count
    sw.start();
    clock.advance(5 * SEC);
    // Each stop reports only its own run, not the total.
    assert_eq!(sw.stop(), 5 * SEC);
    assert_eq!(sw.elapsed(), 7 * SEC);
}

#[test]
fn elapsed_includes_current_run() {
    let (mut sw, clock) = Stopwatch::new_mocked();
    sw.start();
    clock.advance(SEC);
    sw.stop();
    sw.start();
    clock.advance(4 * SEC);
    assert_eq!(sw.elapsed(), 5 * SEC);
    clock.advance(SEC);
    assert_eq!(sw.elapsed(), 6 * SEC);
    assert!(sw.is_running());
}

#[test]
#[should_panic(expected = "already running")]
fn start_while_running_panics() {
    let mut sw = Stopwatch::new();
    sw.start();
    sw.start();
}

#[test]
#[should_panic(expected = "not running")]
fn stop_on_new_stopwatch_panics() {
    let mut sw = Stopwatch::new();
    sw.stop();
}

#[test]
#[should_panic(expected = "not running")]
fn stop_twice_panics() {
    let mut sw = Stopwatch::new();
    sw.start();
    sw.stop();
    sw.stop();
}

#[test]
fn system_clock_measures_real_time() {
    let mut sw = Stopwatch::new();
    sw.start();
    std::thread::sleep(Duration::from_millis(10));
    let run = sw.stop();
    assert!(run >= Duration::from_millis(10), "run was {run:?}");
    assert_eq!(sw.elapsed(), run);
}
