//! Behavioral tests for `Stopwatch`.

use std::time::Duration;

use stopwatch::Stopwatch;

const SEC: Duration = Duration::from_secs(1);

#[test]
fn new_is_stopped_and_empty() {
    let watch = Stopwatch::new();
    assert!(!watch.is_running());
    assert_eq!(watch.elapsed(), Duration::ZERO);
}

#[test]
fn start_and_stop_toggle_running() {
    let (mut watch, _clock) = Stopwatch::new_mocked();
    watch.start();
    assert!(watch.is_running());
    watch.stop();
    assert!(!watch.is_running());
}

#[test]
fn stop_returns_length_of_that_run_only() {
    let (mut watch, clock) = Stopwatch::new_mocked();

    watch.start();
    clock.advance(2 * SEC);
    assert_eq!(watch.stop(), 2 * SEC);

    watch.start();
    clock.advance(5 * SEC);
    assert_eq!(watch.stop(), 5 * SEC);
}

#[test]
fn elapsed_accumulates_across_runs() {
    let (mut watch, clock) = Stopwatch::new_mocked();

    watch.start();
    clock.advance(2 * SEC);
    watch.stop();

    watch.start();
    clock.advance(3 * SEC);
    watch.stop();

    assert_eq!(watch.elapsed(), 5 * SEC);
}

#[test]
fn time_while_stopped_is_not_counted() {
    let (mut watch, clock) = Stopwatch::new_mocked();

    watch.start();
    clock.advance(SEC);
    watch.stop();

    clock.advance(100 * SEC);
    assert_eq!(watch.elapsed(), SEC);

    watch.start();
    clock.advance(SEC);
    assert_eq!(watch.stop(), SEC);
    assert_eq!(watch.elapsed(), 2 * SEC);
}

#[test]
fn elapsed_includes_current_run() {
    let (mut watch, clock) = Stopwatch::new_mocked();

    watch.start();
    clock.advance(4 * SEC);
    watch.stop();

    watch.start();
    clock.advance(SEC);
    assert_eq!(watch.elapsed(), 5 * SEC);

    clock.advance(SEC);
    assert_eq!(watch.elapsed(), 6 * SEC);
    assert!(watch.is_running());
}

#[test]
fn real_clock_measures_nonzero_time() {
    let mut watch = Stopwatch::new();
    watch.start();
    std::thread::sleep(Duration::from_millis(10));
    let run = watch.stop();
    assert!(run >= Duration::from_millis(10), "run was {run:?}");
    assert_eq!(watch.elapsed(), run);
}

#[test]
#[should_panic(expected = "while not running")]
fn stop_on_new_stopwatch_panics() {
    Stopwatch::new().stop();
}

#[test]
#[should_panic(expected = "while not running")]
fn double_stop_panics() {
    let mut watch = Stopwatch::new();
    watch.start();
    watch.stop();
    watch.stop();
}

#[test]
#[should_panic(expected = "while already running")]
fn double_start_panics() {
    let mut watch = Stopwatch::new();
    watch.start();
    watch.start();
}
