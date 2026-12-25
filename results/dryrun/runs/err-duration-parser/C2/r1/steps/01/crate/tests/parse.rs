//! Tests for `parse_duration`.

use std::time::Duration;

use durparse::{ParseError, parse_duration};

fn ok(input: &str) -> Duration {
    parse_duration(input).unwrap_or_else(|e| panic!("{input:?} failed: {e}"))
}

fn err(input: &str) -> ParseError {
    match parse_duration(input) {
        Ok(d) => panic!("{input:?} unexpectedly parsed as {d:?}"),
        Err(e) => e,
    }
}

/// Asserts that exactly one `is_*` method holds, so the kinds stay mutually exclusive.
fn kinds(e: &ParseError) -> Vec<&'static str> {
    [
        ("empty_input", e.is_empty_input()),
        ("expected_number", e.is_expected_number()),
        ("fractional_number", e.is_fractional_number()),
        ("missing_unit", e.is_missing_unit()),
        ("unknown_unit", e.is_unknown_unit()),
        ("duplicate_unit", e.is_duplicate_unit()),
        ("unit_out_of_order", e.is_unit_out_of_order()),
        ("overflow", e.is_overflow()),
    ]
    .into_iter()
    .filter_map(|(name, set)| set.then_some(name))
    .collect()
}

fn assert_err(input: &str, kind: &str, offset: usize) {
    let e = err(input);
    assert_eq!(kinds(&e), [kind], "kind for {input:?}");
    assert_eq!(e.offset(), offset, "offset for {input:?}");
}

#[test]
fn single_units() {
    assert_eq!(ok("2d"), Duration::from_secs(2 * 86_400));
    assert_eq!(ok("3h"), Duration::from_secs(3 * 3_600));
    assert_eq!(ok("4m"), Duration::from_secs(4 * 60));
    assert_eq!(ok("90s"), Duration::from_secs(90));
    assert_eq!(ok("250ms"), Duration::from_millis(250));
    assert_eq!(ok("0s"), Duration::ZERO);
    assert_eq!(ok("007s"), Duration::from_secs(7));
}

#[test]
fn combined_units() {
    assert_eq!(ok("1h30m"), Duration::from_secs(5_400));
    assert_eq!(ok("1h 30m"), Duration::from_secs(5_400));
    assert_eq!(ok("2d 4h"), Duration::from_secs(52 * 3_600));
    assert_eq!(ok("1h   5s"), Duration::from_secs(3_605));
    assert_eq!(
        ok("1d2h3m4s5ms"),
        Duration::from_secs(86_400 + 2 * 3_600 + 3 * 60 + 4) + Duration::from_millis(5)
    );
    assert_eq!(ok("1m 1ms"), Duration::from_millis(60_001));
    assert_eq!(ok("1s1ms"), Duration::from_millis(1_001));
}

#[test]
fn empty_input() {
    assert_err("", "empty_input", 0);
}

#[test]
fn expected_number() {
    assert_err(" ", "expected_number", 0);
    assert_err(" 1s", "expected_number", 0);
    assert_err("1s ", "expected_number", 2);
    assert_err("1h  ", "expected_number", 2);
    assert_err("h", "expected_number", 0);
    assert_err("-5s", "expected_number", 0);
    assert_err("+5s", "expected_number", 0);
    assert_err("1h ,", "expected_number", 3);
}

#[test]
fn missing_unit() {
    assert_err("90", "missing_unit", 0);
    assert_err("90 s", "missing_unit", 0);
    assert_err("1h 30", "missing_unit", 3);
    assert_err("1h30", "missing_unit", 2);
}

#[test]
fn unknown_unit() {
    assert_err("5x", "unknown_unit", 1);
    assert_err("1h 30min", "unknown_unit", 5);
    assert_err("5H", "unknown_unit", 1);
    assert_err("5us", "unknown_unit", 1);
    assert_err("1h,2m", "unknown_unit", 1);
    // Non-ASCII units are reported at a char boundary.
    assert_err("1h 5µs", "unknown_unit", 4);
    // Non-ASCII digits are not numbers.
    assert_err("٣s", "expected_number", 0);
}

#[test]
fn fractional_number() {
    assert_err("1.5h", "fractional_number", 0);
    assert_err("1h 0.5m", "fractional_number", 3);
    assert_err("1.h", "fractional_number", 0);
}

#[test]
fn duplicate_unit() {
    assert_err("1m 2m", "duplicate_unit", 3);
    assert_err("1s1s", "duplicate_unit", 2);
}

#[test]
fn unit_out_of_order() {
    assert_err("30m1h", "unit_out_of_order", 3);
    assert_err("1ms 1s", "unit_out_of_order", 4);
    assert_err("1h 1d", "unit_out_of_order", 3);
}

#[test]
fn overflow_boundaries() {
    // u64::MAX nanoseconds is 18_446_744_073.709_551_615 seconds.
    assert_eq!(
        ok("18446744073709ms"),
        Duration::from_millis(18_446_744_073_709)
    );
    assert_eq!(
        ok("18446744073s 709ms"),
        Duration::from_millis(18_446_744_073_709)
    );
    assert_err("18446744074s", "overflow", 0);
    assert_err("18446744073s 710ms", "overflow", 13);
    assert_err("213504d", "overflow", 0);
    assert_eq!(ok("213503d"), Duration::from_secs(213_503 * 86_400));
    // Larger than u64 even before scaling.
    assert_err("1h 99999999999999999999999s", "overflow", 3);
}

#[test]
fn earliest_error_is_reported() {
    assert_err("99999999999999999999s 1h", "overflow", 0);
    assert_err("1s 99999999999999999999h", "unit_out_of_order", 3);
}

#[test]
fn display_mentions_offset() {
    let e = err("1h 30x");
    assert_eq!(
        e.to_string(),
        "unknown unit (expected d, h, m, s or ms) at byte offset 5"
    );
}

#[test]
fn error_is_well_behaved() {
    fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_traits::<ParseError>();

    let e = err("");
    let _ = e.backtrace();
    assert!(!format!("{e:?}").is_empty());
}
