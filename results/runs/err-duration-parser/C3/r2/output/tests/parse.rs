//! Integration tests for `durparse::parse_duration`.

use std::time::Duration;

use durparse::{ParseError, parse_duration};

/// Names the error kind, checking that exactly one `is_*` predicate holds.
fn kind(err: &ParseError) -> &'static str {
    let kinds = [
        (err.is_empty_input(), "empty"),
        (err.is_unexpected_char(), "unexpected_char"),
        (err.is_missing_unit(), "missing_unit"),
        (err.is_unknown_unit(), "unknown_unit"),
        (err.is_fractional(), "fractional"),
        (err.is_duplicate_unit(), "duplicate_unit"),
        (err.is_misordered_unit(), "misordered_unit"),
        (err.is_overflow(), "overflow"),
    ];
    let matching: Vec<_> = kinds
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, n)| *n)
        .collect();
    assert_eq!(
        matching.len(),
        1,
        "expected exactly one kind, got {matching:?} for {err:?}"
    );
    matching[0]
}

#[track_caller]
fn assert_err(input: &str, expected_kind: &str, expected_offset: usize) {
    let err = parse_duration(input).expect_err(input);
    assert_eq!(
        (kind(&err), err.offset()),
        (expected_kind, expected_offset),
        "input {input:?}"
    );
    assert!(err.offset() <= input.len());
    assert!(input.is_char_boundary(err.offset()));
}

#[track_caller]
fn assert_ok(input: &str, expected: Duration) {
    assert_eq!(parse_duration(input).unwrap(), expected, "input {input:?}");
}

const fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

#[test]
fn single_components() {
    assert_ok("90s", secs(90));
    assert_ok("250ms", Duration::from_millis(250));
    assert_ok("5m", secs(300));
    assert_ok("2h", secs(7200));
    assert_ok("1d", secs(86_400));
    assert_ok("0s", Duration::ZERO);
    assert_ok("007m", secs(420));
}

#[test]
fn combined_components() {
    assert_ok("1h30m", secs(5400));
    assert_ok("2d 4h", secs(2 * 86_400 + 4 * 3600));
    assert_ok("1d2h3m4s5ms", Duration::from_millis(93_784_005));
    assert_ok("1d 2h 3m 4s 5ms", Duration::from_millis(93_784_005));
    assert_ok("1m 500ms", Duration::from_millis(60_500));
    assert_ok("1s500ms", Duration::from_millis(1500));
}

#[test]
fn units_may_be_skipped() {
    assert_ok("1d 1s", secs(86_401));
    assert_ok("3h 7ms", Duration::from_millis(3 * 3_600_000 + 7));
}

#[test]
fn spaces_are_flexible() {
    assert_ok("  1h   30m  ", secs(5400));
    assert_ok(" 90s", secs(90));
}

#[test]
fn accepts_owned_strings() {
    assert_eq!(parse_duration(String::from("1m")).unwrap(), secs(60));
}

#[test]
fn empty_input() {
    assert_err("", "empty", 0);
    assert_err("   ", "empty", 0);
}

#[test]
fn number_without_unit() {
    assert_err("90", "missing_unit", 2);
    assert_err("1h30", "missing_unit", 4);
    assert_err("1h 30 ", "missing_unit", 5);
    assert_err("5-", "missing_unit", 1);
}

#[test]
fn unknown_unit() {
    assert_err("5x", "unknown_unit", 1);
    assert_err("1hr", "unknown_unit", 1);
    assert_err("1h 30min", "unknown_unit", 5);
    assert_err("1H", "unknown_unit", 1);
    assert_err("10us", "unknown_unit", 2);
    assert_err("10µs", "unknown_unit", 2);
}

#[test]
fn fractional_number() {
    assert_err("1.5h", "fractional", 1);
    assert_err("1h 0.5m", "fractional", 4);
    assert_err("1.h", "fractional", 1);
}

#[test]
fn unexpected_characters() {
    assert_err("h", "unexpected_char", 0);
    assert_err("-5s", "unexpected_char", 0);
    assert_err("+5s", "unexpected_char", 0);
    assert_err("1h, 2m", "unexpected_char", 2);
    assert_err("1h\t2m", "unexpected_char", 2);
    assert_err("1h ms", "unexpected_char", 3);
    assert_err(".5s", "unexpected_char", 0);
    assert_err("é1s", "unexpected_char", 0);
}

#[test]
fn duplicate_units() {
    assert_err("1h1h", "duplicate_unit", 3);
    assert_err("1h 2m 3m", "duplicate_unit", 7);
    assert_err("1ms 2ms", "duplicate_unit", 5);
}

#[test]
fn misordered_units() {
    assert_err("30m1h", "misordered_unit", 4);
    assert_err("1s 1d", "misordered_unit", 4);
    assert_err("5ms 1s", "misordered_unit", 5);
}

#[test]
fn overflow_boundary() {
    // u64::MAX nanoseconds is 18_446_744_073_709_551_615 ns.
    let max_ms = u64::MAX / 1_000_000;
    assert_ok(&format!("{max_ms}ms"), Duration::from_millis(max_ms));
    assert_err(&format!("{}ms", max_ms + 1), "overflow", 0);

    let max_days = u64::MAX / (86_400 * 1_000_000_000);
    assert_ok(&format!("{max_days}d"), secs(max_days * 86_400));
    assert_err(&format!("{}d", max_days + 1), "overflow", 0);
}

#[test]
fn overflow_points_at_offending_component() {
    let max_days = u64::MAX / (86_400 * 1_000_000_000);
    let input = format!("{max_days}d 24h");
    assert_err(&input, "overflow", input.len() - 3);
}

#[test]
fn number_too_large_for_u64() {
    assert_err("1h 99999999999999999999999s", "overflow", 3);
}

#[test]
fn unit_problems_take_priority_over_overflow() {
    assert_err("99999999999999999999999x", "unknown_unit", 23);
    assert_err("99999999999999999999999", "missing_unit", 23);
}

#[test]
fn display_mentions_problem_and_offset() {
    let msg = parse_duration("1h 30x").unwrap_err().to_string();
    assert!(msg.starts_with("unknown unit at byte 5"), "{msg}");
}

#[test]
fn error_is_std_error() {
    fn takes_error(_: &dyn std::error::Error) {}
    takes_error(&parse_duration("").unwrap_err());
}
