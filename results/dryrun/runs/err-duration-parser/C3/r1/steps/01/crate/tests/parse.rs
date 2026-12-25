//! Integration tests for `durparse::parse_duration`.

use std::time::Duration;

use durparse::{ParseError, parse_duration};

fn ok(input: &str) -> Duration {
    parse_duration(input).unwrap_or_else(|e| panic!("{input:?} should parse: {e}"))
}

fn err(input: &str) -> ParseError {
    match parse_duration(input) {
        Ok(d) => panic!("{input:?} should fail, got {d:?}"),
        Err(e) => e,
    }
}

const fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

#[test]
fn single_components() {
    assert_eq!(ok("90s"), secs(90));
    assert_eq!(ok("250ms"), Duration::from_millis(250));
    assert_eq!(ok("5m"), secs(300));
    assert_eq!(ok("2h"), secs(7200));
    assert_eq!(ok("1d"), secs(86_400));
    assert_eq!(ok("0s"), Duration::ZERO);
    assert_eq!(ok("007s"), secs(7));
}

#[test]
fn combined_components() {
    assert_eq!(ok("1h30m"), secs(5400));
    assert_eq!(ok("2d 4h"), secs(2 * 86_400 + 4 * 3600));
    assert_eq!(ok("1d2h3m4s5ms"), Duration::from_millis(93_784_005));
    assert_eq!(ok("1d 2h 3m 4s 5ms"), ok("1d2h3m4s5ms"));
    assert_eq!(ok("1h  30m"), secs(5400));
    assert_eq!(ok("1m500ms"), Duration::from_millis(60_500));
    // Units may be skipped as long as order is kept.
    assert_eq!(ok("1d 1s"), secs(86_401));
}

#[test]
fn surrounding_spaces_are_ignored() {
    assert_eq!(ok("  1h "), secs(3600));
}

#[test]
fn accepts_owned_and_borrowed_strings() {
    assert_eq!(parse_duration(String::from("1s")).unwrap(), secs(1));
    assert_eq!(parse_duration("1s").unwrap(), secs(1));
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
fn missing_unit() {
    let e = err("90");
    assert!(e.is_missing_unit());
    assert_eq!(e.offset(), 2);

    let e = err("1h 30");
    assert!(e.is_missing_unit());
    assert_eq!(e.offset(), 5);

    // The unit must follow the number directly.
    let e = err("5 m");
    assert!(e.is_missing_unit());
    assert_eq!(e.offset(), 1);
}

#[test]
fn unknown_unit() {
    let e = err("5x");
    assert!(e.is_unknown_unit());
    assert_eq!(e.offset(), 1);

    for input in ["1h 30min", "1h 30mss", "1h 30M", "1h 30µs"] {
        let e = err(input);
        assert!(e.is_unknown_unit(), "{input:?}: {e}");
        assert_eq!(e.offset(), 5, "{input:?}");
    }
}

#[test]
fn fractional_number() {
    let e = err("1.5h");
    assert!(e.is_fractional());
    assert_eq!(e.offset(), 0);

    let e = err("1h 0.5m");
    assert!(e.is_fractional());
    assert_eq!(e.offset(), 3);

    let e = err(".5s");
    assert!(e.is_fractional());
    assert_eq!(e.offset(), 0);
}

#[test]
fn unexpected_characters() {
    for (input, offset) in [
        ("-5m", 0),
        ("+5m", 0),
        ("h", 0),
        ("1h,30m", 2),
        ("1h\t30m", 2),
        ("1h-", 2),
        ("٣s", 0), // non-ASCII digit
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
fn out_of_order() {
    let e = err("30m1h");
    assert!(e.is_out_of_order());
    assert_eq!(e.offset(), 3);

    let e = err("1s 5m");
    assert!(e.is_out_of_order());
    assert_eq!(e.offset(), 3);

    let e = err("500ms 1s");
    assert!(e.is_out_of_order());
    assert_eq!(e.offset(), 6);
}

#[test]
fn largest_representable_total() {
    // u64::MAX nanoseconds = 18_446_744_073_709_551_615 ns.
    let max = ok("213503d 23h 34m 33s 709ms");
    assert_eq!(max, Duration::from_nanos(u64::MAX - 551_615));
}

#[test]
fn overflow() {
    // One millisecond past the largest representable total.
    let e = err("213503d 23h 34m 33s 710ms");
    assert!(e.is_overflow());
    assert_eq!(e.offset(), 20);

    // A single component that overflows.
    let e = err("213504d");
    assert!(e.is_overflow());
    assert_eq!(e.offset(), 0);

    // A number that does not even fit in a u64.
    let e = err("1h 99999999999999999999999s");
    assert!(e.is_overflow());
    assert_eq!(e.offset(), 3);
}

#[test]
fn first_problem_is_reported() {
    let e = err("1x 30m1h");
    assert!(e.is_unknown_unit());
    assert_eq!(e.offset(), 1);
}

#[test]
fn exactly_one_kind_matches() {
    for input in ["", "-", "5", "5x", "1.5s", "1s1s", "1s1h", "999999999999d"] {
        let e = err(input);
        let kinds = [
            e.is_empty_input(),
            e.is_unexpected_char(),
            e.is_missing_unit(),
            e.is_unknown_unit(),
            e.is_fractional(),
            e.is_duplicate_unit(),
            e.is_out_of_order(),
            e.is_overflow(),
        ];
        assert_eq!(kinds.iter().filter(|k| **k).count(), 1, "{input:?}: {e}");
    }
}

#[test]
fn offset_is_a_char_boundary() {
    for input in ["é5s", "1h é", "1h 5é", "1h 30µs"] {
        let e = err(input);
        assert!(input.is_char_boundary(e.offset()), "{input:?}: {e}");
    }
}

#[test]
fn display_names_problem_and_offset() {
    let msg = err("1h 30x").to_string();
    assert!(msg.contains("unknown unit"), "{msg}");
    assert!(msg.contains("byte 5"), "{msg}");
    assert!(!msg.contains('\n'), "{msg}");
}

#[test]
fn error_is_send_sync_and_std_error() {
    fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_traits::<ParseError>();
}
