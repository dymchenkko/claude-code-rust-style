//! Integration tests for `parse_duration`.

use std::time::Duration;

use durparse::{ParseError, parse_duration};

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

fn ok(input: &str) -> Duration {
    parse_duration(input).unwrap_or_else(|e| panic!("{input:?} should parse, got {e}"))
}

fn err(input: &str) -> ParseError {
    match parse_duration(input) {
        Ok(d) => panic!("{input:?} should fail, got {d:?}"),
        Err(e) => e,
    }
}

/// Returns how many `is_*` predicates hold, which must always be exactly one.
fn kinds_set(e: &ParseError) -> usize {
    [
        e.is_empty_input(),
        e.is_unexpected_char(),
        e.is_missing_unit(),
        e.is_unknown_unit(),
        e.is_fractional(),
        e.is_duplicate_unit(),
        e.is_out_of_order(),
        e.is_overflow(),
    ]
    .into_iter()
    .filter(|&b| b)
    .count()
}

#[test]
fn single_components() {
    assert_eq!(ok("90s"), Duration::from_secs(90));
    assert_eq!(ok("250ms"), Duration::from_millis(250));
    assert_eq!(ok("5m"), Duration::from_secs(5 * MINUTE));
    assert_eq!(ok("3h"), Duration::from_secs(3 * HOUR));
    assert_eq!(ok("2d"), Duration::from_secs(2 * DAY));
    assert_eq!(ok("0s"), Duration::ZERO);
}

#[test]
fn combined_components() {
    assert_eq!(ok("1h30m"), Duration::from_secs(HOUR + 30 * MINUTE));
    assert_eq!(ok("2d 4h"), Duration::from_secs(2 * DAY + 4 * HOUR));
    assert_eq!(
        ok("1d2h3m4s5ms"),
        Duration::from_secs(DAY + 2 * HOUR + 3 * MINUTE + 4) + Duration::from_millis(5)
    );
    assert_eq!(ok("1m 1s 1ms"), Duration::from_millis(61_001));
    assert_eq!(ok("1h 0m 0s"), Duration::from_secs(HOUR));
}

#[test]
fn m_and_ms_are_distinguished() {
    assert_eq!(ok("1m5s"), Duration::from_secs(65));
    assert_eq!(ok("1m5ms"), Duration::from_millis(60_005));
    assert_eq!(ok("1s1ms"), Duration::from_millis(1_001));
}

#[test]
fn spacing_is_flexible_between_components() {
    assert_eq!(ok("  1h   30m  "), Duration::from_secs(HOUR + 30 * MINUTE));
}

#[test]
fn leading_zeros_and_large_numbers_are_accepted() {
    assert_eq!(ok("007s"), Duration::from_secs(7));
    assert_eq!(ok("90m"), Duration::from_secs(90 * MINUTE));
}

#[test]
fn accepts_owned_strings() {
    assert_eq!(
        parse_duration(String::from("1s")),
        Ok(Duration::from_secs(1))
    );
}

#[test]
fn empty_input() {
    for input in ["", "   "] {
        let e = err(input);
        assert!(e.is_empty_input(), "{input:?}: {e}");
        assert_eq!(e.offset(), 0);
    }
}

#[test]
fn number_without_unit() {
    let e = err("30");
    assert!(e.is_missing_unit());
    assert_eq!(e.offset(), 2);

    let e = err("1h30");
    assert!(e.is_missing_unit());
    assert_eq!(e.offset(), 4);

    // The unit must follow the number directly.
    let e = err("5 s");
    assert!(e.is_missing_unit());
    assert_eq!(e.offset(), 1);
}

#[test]
fn unknown_unit() {
    let e = err("10x");
    assert!(e.is_unknown_unit());
    assert_eq!(e.offset(), 2);

    let e = err("1h 30min");
    assert!(e.is_unknown_unit());
    assert_eq!(e.offset(), 5);

    // Units are case-sensitive.
    assert!(err("1H").is_unknown_unit());
    // `us` is not supported, nor are non-ASCII units.
    assert!(err("5us").is_unknown_unit());
    let e = err("1s 5µs");
    assert!(e.is_unknown_unit());
    assert_eq!(e.offset(), 4);
}

#[test]
fn fractional_number() {
    let e = err("1.5h");
    assert!(e.is_fractional());
    assert_eq!(e.offset(), 0);

    let e = err("1h 0.5m");
    assert!(e.is_fractional());
    assert_eq!(e.offset(), 3);

    assert!(err("2.h").is_fractional());
    assert!(err("2.5").is_fractional());
}

#[test]
fn unexpected_characters() {
    for (input, offset) in [
        ("-5s", 0),
        ("h", 0),
        ("1h,30m", 2),
        ("1h\t30m", 2),
        ("+1s", 0),
        ("1s.", 2),
    ] {
        let e = err(input);
        assert!(e.is_unexpected_char(), "{input:?}: {e}");
        assert_eq!(e.offset(), offset, "{input:?}");
    }
}

#[test]
fn duplicate_unit() {
    let e = err("1h 2h");
    assert!(e.is_duplicate_unit());
    assert_eq!(e.offset(), 3);

    // Reported as a duplicate even though it is also out of order.
    let e = err("1h30m1h");
    assert!(e.is_duplicate_unit());
    assert_eq!(e.offset(), 5);
}

#[test]
fn out_of_order_units() {
    let e = err("30m1h");
    assert!(e.is_out_of_order());
    assert_eq!(e.offset(), 3);

    let e = err("5ms 1s");
    assert!(e.is_out_of_order());
    assert_eq!(e.offset(), 4);
}

#[test]
fn largest_representable_values_parse() {
    // u64::MAX nanoseconds is 18_446_744_073_709_551_615 ns.
    let max = Duration::from_nanos(u64::MAX);
    assert!(ok("18446744073709ms") <= max);
    assert!(ok("213503d") <= max);
    assert_eq!(
        ok("213503d 23h 34m 33s 709ms"),
        Duration::from_nanos(u64::MAX - 551_615)
    );
}

#[test]
fn overflow() {
    let e = err("18446744073710ms");
    assert!(e.is_overflow());
    assert_eq!(e.offset(), 0);

    let e = err("213504d");
    assert!(e.is_overflow());

    // Each component fits, but the sum does not.
    let e = err("213503d 24h");
    assert!(e.is_overflow());
    assert_eq!(e.offset(), 8);

    // A number too large for u64 on its own.
    let e = err("1s 99999999999999999999999ms");
    assert!(e.is_overflow());
    assert_eq!(e.offset(), 3);
}

#[test]
fn exactly_one_kind_per_error() {
    for input in ["", "30", "10x", "1.5h", "-1s", "1h1h", "1m1h", "999999d"] {
        assert_eq!(kinds_set(&err(input)), 1, "{input:?}");
    }
}

#[test]
fn offsets_are_char_boundaries_within_input() {
    for input in ["", "é", "1é", "1hé", "1h 2µs", "  ", "12"] {
        let e = err(input);
        assert!(e.offset() <= input.len(), "{input:?}");
        assert!(input.is_char_boundary(e.offset()), "{input:?}");
    }
}

#[test]
fn display_names_problem_and_offset() {
    assert_eq!(err("1h30").to_string(), "missing unit at byte 4");
    assert_eq!(
        err("30m1h").to_string(),
        "units must go from largest to smallest at byte 3"
    );
}

#[test]
fn error_is_std_error_and_send_sync() {
    fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_traits::<ParseError>();
}
