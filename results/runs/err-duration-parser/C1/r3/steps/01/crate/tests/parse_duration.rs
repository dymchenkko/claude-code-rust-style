//! Tests for the public API of `durparse`.

use std::time::Duration;

use durparse::{ParseError, ParseErrorKind, parse_duration};

/// Asserts that parsing `text` fails with `kind` at byte `offset`.
#[track_caller]
fn assert_error(text: &str, offset: usize, kind: ParseErrorKind) {
    let err = parse_duration(text).unwrap_err();
    assert_eq!(
        (err.offset(), err.kind()),
        (offset, kind),
        "unexpected error for {text:?}: {err}"
    );
}

#[test]
fn parses_single_components() {
    assert_eq!(parse_duration("2d"), Ok(Duration::from_secs(2 * 86_400)));
    assert_eq!(parse_duration("3h"), Ok(Duration::from_secs(3 * 3_600)));
    assert_eq!(parse_duration("5m"), Ok(Duration::from_secs(300)));
    assert_eq!(parse_duration("90s"), Ok(Duration::from_secs(90)));
    assert_eq!(parse_duration("250ms"), Ok(Duration::from_millis(250)));
}

#[test]
fn parses_zero() {
    assert_eq!(parse_duration("0s"), Ok(Duration::ZERO));
    assert_eq!(parse_duration("0d0ms"), Ok(Duration::ZERO));
}

#[test]
fn parses_leading_zeros() {
    assert_eq!(parse_duration("007s"), Ok(Duration::from_secs(7)));
}

#[test]
fn parses_adjacent_components() {
    assert_eq!(parse_duration("1h30m"), Ok(Duration::from_secs(5_400)));
    assert_eq!(
        parse_duration("1d2h3m4s5ms"),
        Ok(Duration::from_millis(93_784_005))
    );
}

#[test]
fn parses_space_separated_components() {
    assert_eq!(parse_duration("2d 4h"), Ok(Duration::from_secs(187_200)));
    assert_eq!(parse_duration("1m   30s"), Ok(Duration::from_secs(90)));
    assert_eq!(parse_duration("1h 30m15s"), Ok(Duration::from_secs(5_415)));
}

#[test]
fn distinguishes_minutes_from_milliseconds() {
    assert_eq!(parse_duration("1m5s"), Ok(Duration::from_secs(65)));
    assert_eq!(parse_duration("1m5ms"), Ok(Duration::from_millis(60_005)));
    assert_eq!(parse_duration("1s5ms"), Ok(Duration::from_millis(1_005)));
}

#[test]
fn parses_largest_representable_duration() {
    // u64::MAX nanoseconds is 18446744073.709551615 seconds.
    assert_eq!(
        parse_duration("18446744073s 709ms"),
        Ok(Duration::from_millis(18_446_744_073_709))
    );
}

#[test]
fn rejects_empty_input() {
    assert_error("", 0, ParseErrorKind::Empty);
}

#[test]
fn rejects_missing_number() {
    assert_error("h", 0, ParseErrorKind::ExpectedNumber);
    assert_error("-5s", 0, ParseErrorKind::ExpectedNumber);
    assert_error("+5s", 0, ParseErrorKind::ExpectedNumber);
    assert_error("1h,30m", 2, ParseErrorKind::ExpectedNumber);
    assert_error("1h m", 3, ParseErrorKind::ExpectedNumber);
}

#[test]
fn rejects_surrounding_whitespace() {
    assert_error(" 1h", 0, ParseErrorKind::ExpectedNumber);
    assert_error("1h ", 3, ParseErrorKind::ExpectedNumber);
    assert_error("   ", 0, ParseErrorKind::ExpectedNumber);
    assert_error("1h\t30m", 2, ParseErrorKind::ExpectedNumber);
}

#[test]
fn rejects_missing_unit() {
    assert_error("90", 2, ParseErrorKind::MissingUnit);
    assert_error("1h 30", 5, ParseErrorKind::MissingUnit);
    assert_error("1 h", 1, ParseErrorKind::MissingUnit);
}

#[test]
fn rejects_unknown_unit() {
    assert_error("5w", 1, ParseErrorKind::UnknownUnit);
    assert_error("5min", 1, ParseErrorKind::UnknownUnit);
    assert_error("1h30M", 4, ParseErrorKind::UnknownUnit);
    assert_error("1h 5µs", 4, ParseErrorKind::UnknownUnit);
}

#[test]
fn rejects_fractional_numbers() {
    assert_error("1.5h", 1, ParseErrorKind::Fractional);
    assert_error("1h 0.5m", 4, ParseErrorKind::Fractional);
    assert_error("1.", 1, ParseErrorKind::Fractional);
}

#[test]
fn rejects_duplicate_units() {
    assert_error("1h2h", 2, ParseErrorKind::DuplicateUnit);
    assert_error("1h 30m 1h", 7, ParseErrorKind::DuplicateUnit);
}

#[test]
fn rejects_out_of_order_units() {
    assert_error("30m1h", 3, ParseErrorKind::OutOfOrder);
    assert_error("1d 5ms 3s", 7, ParseErrorKind::OutOfOrder);
}

#[test]
fn rejects_overflowing_totals() {
    assert_error("18446744073s 710ms", 13, ParseErrorKind::Overflow);
    assert_error("213504d", 0, ParseErrorKind::Overflow);
    assert_error("1h 18446744073709551616ms", 3, ParseErrorKind::Overflow);
    assert_error(
        "99999999999999999999999999999s",
        0,
        ParseErrorKind::Overflow,
    );
}

#[test]
fn reports_first_problem() {
    // The out-of-order component comes before the unknown unit.
    assert_error("1s 1m 1x", 3, ParseErrorKind::OutOfOrder);
}

#[test]
fn offsets_are_byte_offsets() {
    // `µ` is two bytes in UTF-8.
    let text = "1h µ";
    let err = parse_duration(text).unwrap_err();
    assert_eq!(err.offset(), 3);
    assert_eq!(&text[err.offset()..], "µ");
}

#[test]
fn error_displays_kind_and_offset() {
    let err: ParseError = parse_duration("1h30x").unwrap_err();
    assert_eq!(
        err.to_string(),
        "unknown unit (expected d, h, m, s or ms) at byte 4"
    );
    let boxed: Box<dyn std::error::Error> = Box::new(err);
    assert!(boxed.source().is_none());
}
