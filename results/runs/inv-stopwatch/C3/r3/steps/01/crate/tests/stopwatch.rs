use std::time::Duration;

use stopwatch::Stopwatch;

const SEC: Duration = Duration::from_secs(1);

#[test]
fn new_is_stopped_and_zero() {
    let sw = Stopwatch::new();
    assert!(!sw.is_running());
    assert_eq!(sw.elapsed(), Duration::ZERO);
}

#[test]
fn stop_returns_length_of_run() {
    let (mut sw, clock) = Stopwatch::new_mocked();
    sw.start();
    clock.advance(3 * SEC);
    assert_eq!(sw.stop(), 3 * SEC);
    assert_eq!(sw.elapsed(), 3 * SEC);
}

#[test]
fn runs_accumulate_and_stopped_time_is_excluded() {
    let (mut sw, clock) = Stopwatch::new_mocked();
    sw.start();
    clock.advance(2 * SEC);
    sw.stop();

    clock.advance(100 * SEC); // stopped; must not count
    assert_eq!(sw.elapsed(), 2 * SEC);

    sw.start();
    clock.advance(5 * SEC);
    // Second run's length excludes the first run.
    assert_eq!(sw.stop(), 5 * SEC);
    assert_eq!(sw.elapsed(), 7 * SEC);
}

#[test]
fn elapsed_includes_current_run_while_running() {
    let (mut sw, clock) = Stopwatch::new_mocked();
    sw.start();
    clock.advance(SEC);
    sw.stop();

    sw.start();
    clock.advance(4 * SEC);
    assert!(sw.is_running());
    assert_eq!(sw.elapsed(), 5 * SEC);
    clock.advance(SEC);
    assert_eq!(sw.elapsed(), 6 * SEC);
}

#[test]
fn is_running_tracks_start_and_stop() {
    let mut sw = Stopwatch::new();
    sw.start();
    assert!(sw.is_running());
    sw.stop();
    assert!(!sw.is_running());
}

#[test]
fn real_clock_measures_nonzero_time() {
    let mut sw = Stopwatch::new();
    sw.start();
    std::thread::sleep(Duration::from_millis(10));
    let run = sw.stop();
    assert!(run >= Duration::from_millis(10), "run was {run:?}");
    assert_eq!(sw.elapsed(), run);
}

#[test]
#[should_panic(expected = "stop called while not running")]
fn stop_without_start_panics() {
    Stopwatch::new().stop();
}

#[test]
#[should_panic(expected = "stop called while not running")]
fn double_stop_panics() {
    let mut sw = Stopwatch::new();
    sw.start();
    sw.stop();
    sw.stop();
}

#[test]
#[should_panic(expected = "start called while already running")]
fn double_start_panics() {
    let mut sw = Stopwatch::new();
    sw.start();
    sw.start();
}
