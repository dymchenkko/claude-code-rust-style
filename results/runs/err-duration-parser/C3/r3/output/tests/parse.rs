//! Integration tests for `durparse::parse_duration`.

use std::time::Duration;

use durparse::{ParseError, parse_duration};

fn ok(input: &str) -> Duration {
    parse_duration(input).unwrap_or_else(|e| panic!("{input:?} should parse, got {e}"))
}

fn err(input: &str) -> ParseError {
    match parse_duration(input) {
        Ok(d) => panic!("{input:?} should fail, got {d:?}"),
        Err(e) => e,
    }
}

/// Asserts that `input` fails at `offset` and that exactly the expected kind predicate holds.
fn assert_err(input: &str, offset: usize, check: fn(&ParseError) -> bool) {
    let e = err(input);
    assert_eq!(e.offset(), offset, "offset for {input:?} ({e})");
    assert!(check(&e), "wrong kind for {input:?}: {e}");

    let kinds = [
        e.is_empty_input(),
        e.is_missing_number(),
        e.is_missing_unit(),
        e.is_unknown_unit(),
        e.is_fractional(),
        e.is_duplicate_unit(),
        e.is_out_of_order(),
        e.is_overflow(),
    ];
    assert_eq!(
        kinds.iter().filter(|&&k| k).count(),
        1,
        "kinds for {input:?}: {kinds:?}"
    );
}

#[test]
fn single_components() {
    assert_eq!(ok("90s"), Duration::from_secs(90));
    assert_eq!(ok("250ms"), Duration::from_millis(250));
    assert_eq!(ok("5m"), Duration::from_secs(300));
    assert_eq!(ok("3h"), Duration::from_secs(3 * 3600));
    assert_eq!(ok("2d"), Duration::from_secs(2 * 86_400));
}

#[test]
fn combined_components() {
    assert_eq!(ok("1h30m"), Duration::from_secs(5400));
    assert_eq!(ok("2d 4h"), Duration::from_secs(2 * 86_400 + 4 * 3600));
    assert_eq!(ok("1d2h3m4s5ms"), Duration::from_millis(93_784_005));
    assert_eq!(ok("1d 2h 3m 4s 5ms"), ok("1d2h3m4s5ms"));
    assert_eq!(ok("1m500ms"), Duration::from_millis(60_500));
    assert_eq!(ok("1d 30s"), Duration::from_secs(86_430));
}

#[test]
fn ms_is_not_minutes_then_seconds() {
    // `ms` must be read as one unit, while `m` followed by `5s` is two components.
    assert_eq!(ok("1ms"), Duration::from_millis(1));
    assert_eq!(ok("1m5s"), Duration::from_secs(65));
}

#[test]
fn zero_and_leading_zeros() {
    assert_eq!(ok("0s"), Duration::ZERO);
    assert_eq!(ok("0d0h0m0s0ms"), Duration::ZERO);
    assert_eq!(ok("007m"), Duration::from_secs(420));
}

#[test]
fn surrounding_and_repeated_spaces() {
    assert_eq!(ok("  1h   30m  "), Duration::from_secs(5400));
}

#[test]
fn accepts_owned_strings() {
    assert_eq!(
        parse_duration(String::from("10s")).ok(),
        Some(Duration::from_secs(10))
    );
}

#[test]
fn empty_input() {
    assert_err("", 0, ParseError::is_empty_input);
    assert_err("   ", 0, ParseError::is_empty_input);
}

#[test]
fn missing_number() {
    assert_err("h", 0, ParseError::is_missing_number);
    assert_err("-5s", 0, ParseError::is_missing_number);
    assert_err("+5s", 0, ParseError::is_missing_number);
    assert_err("1h ,30m", 3, ParseError::is_missing_number);
    assert_err("1h\t30m", 2, ParseError::is_missing_number);
    assert_err("1m s", 3, ParseError::is_missing_number);
}

#[test]
fn missing_unit() {
    assert_err("5", 1, ParseError::is_missing_unit);
    assert_err("1h30", 4, ParseError::is_missing_unit);
    assert_err("5 m", 1, ParseError::is_missing_unit);
    assert_err("5-", 1, ParseError::is_missing_unit);
}

#[test]
fn unknown_unit() {
    assert_err("5w", 1, ParseError::is_unknown_unit);
    assert_err("5H", 1, ParseError::is_unknown_unit);
    assert_err("1h 30min", 5, ParseError::is_unknown_unit);
    assert_err("5hm", 1, ParseError::is_unknown_unit);
    assert_err("5µs", 1, ParseError::is_unknown_unit);
}

#[test]
fn fractional() {
    assert_err("1.5h", 1, ParseError::is_fractional);
    assert_err("1h 0.5m", 4, ParseError::is_fractional);
}

#[test]
fn duplicate_unit() {
    assert_err("1h1h", 2, ParseError::is_duplicate_unit);
    assert_err("1h 30m 2h", 7, ParseError::is_duplicate_unit);
}

#[test]
fn out_of_order() {
    assert_err("30m1h", 3, ParseError::is_out_of_order);
    assert_err("1s 1d", 3, ParseError::is_out_of_order);
    assert_err("5ms1s", 3, ParseError::is_out_of_order);
}

#[test]
fn largest_representable_value() {
    let max = u64::MAX;
    let ms = max / 1_000_000;
    let rest = max % 1_000_000;
    // `rest` nanoseconds cannot be written, so the largest input is `ms` milliseconds.
    assert_eq!(ok(&format!("{ms}ms")), Duration::from_nanos(max - rest));
}

#[test]
fn overflow() {
    let too_many_ms = u64::MAX / 1_000_000 + 1;
    assert_err(&format!("{too_many_ms}ms"), 0, ParseError::is_overflow);
    // Larger than u64 itself.
    assert_err("99999999999999999999999s", 0, ParseError::is_overflow);
    // Each component fits on its own, but the sum does not.
    let days = u64::MAX / 86_400_000_000_000;
    assert_err(
        &format!("{days}d 1000h"),
        days.to_string().len() + 2,
        ParseError::is_overflow,
    );
}

#[test]
fn offsets_are_char_boundaries() {
    for input in ["é", "1é", "1h é", "5µs", "1h\u{a0}2m"] {
        let e = err(input);
        assert!(input.is_char_boundary(e.offset()), "{input:?}: {e}");
    }
}

#[test]
fn display_is_single_line_with_offset() {
    let e = err("1h 30x");
    let text = e.to_string();
    assert!(text.contains("byte 5"), "{text}");
    assert!(!text.contains('\n'), "{text}");
}

#[test]
fn error_is_std_error_and_thread_safe() {
    fn check<E: std::error::Error + Send + Sync + 'static>(_: &E) {}
    check(&err("x"));
}
