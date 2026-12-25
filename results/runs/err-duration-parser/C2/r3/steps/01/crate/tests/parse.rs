//! Tests for the public `parse_duration` API.

use std::time::Duration;

use durparse::{ParseDurationError, parse_duration};

const MS: u64 = 1_000_000;
const S: u64 = 1_000 * MS;
const M: u64 = 60 * S;
const H: u64 = 60 * M;
const D: u64 = 24 * H;

fn ok(input: &str) -> Duration {
    parse_duration(input).unwrap_or_else(|e| panic!("{input:?} should parse, got {e}"))
}

fn err(input: &str) -> ParseDurationError {
    match parse_duration(input) {
        Ok(d) => panic!("{input:?} should fail, got {d:?}"),
        Err(e) => e,
    }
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
fn zero_and_leading_zeros() {
    assert_eq!(ok("0s"), Duration::ZERO);
    assert_eq!(ok("0d0h0m0s0ms"), Duration::ZERO);
    assert_eq!(ok("007s"), Duration::from_secs(7));
}

#[test]
fn multiple_components() {
    assert_eq!(ok("1h30m"), Duration::from_secs(5400));
    assert_eq!(ok("2d 4h"), Duration::from_secs(52 * 3600));
    assert_eq!(
        ok("1d2h3m4s5ms"),
        Duration::from_nanos(D + 2 * H + 3 * M + 4 * S + 5 * MS)
    );
    assert_eq!(ok("1d 2h 3m 4s 5ms"), ok("1d2h3m4s5ms"));
    assert_eq!(ok("1m 1ms"), Duration::from_nanos(M + MS));
    assert_eq!(ok("1s500ms"), Duration::from_millis(1500));
}

#[test]
fn values_need_not_be_normalised() {
    assert_eq!(ok("90m"), Duration::from_secs(5400));
    assert_eq!(ok("1h 90m"), Duration::from_secs(9000));
}

#[test]
fn surrounding_and_repeated_spaces_are_allowed() {
    assert_eq!(ok("  1h   30m  "), Duration::from_secs(5400));
}

#[test]
fn largest_representable_value() {
    let max = u64::MAX;
    assert_eq!(
        ok(&format!("{}ms", max / MS)),
        Duration::from_nanos(max / MS * MS)
    );
    // u64::MAX ns = 18446744073709551615 ns = 213503d 23h 34m 33s 709ms + 551615 ns.
    assert_eq!(
        ok("213503d23h34m33s709ms"),
        Duration::from_nanos(213_503 * D + 23 * H + 34 * M + 33 * S + 709 * MS)
    );
}

#[test]
fn empty_input() {
    for input in ["", " ", "    "] {
        let e = err(input);
        assert!(e.is_empty_input(), "{input:?}: {e:?}");
        assert_eq!(e.offset(), 0);
    }
}

#[test]
fn missing_unit() {
    let cases = [("90", 2), ("1h30", 4), ("5 s", 1), ("1h 30 m", 5)];
    for (input, offset) in cases {
        let e = err(input);
        assert!(e.is_missing_unit(), "{input:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{input:?}");
    }
}

#[test]
fn unknown_unit() {
    let cases = [
        ("5w", 1),
        ("1h30x", 4),
        ("10sec", 2),
        ("1mss", 1),
        ("3H", 1),
        ("5µs", 1),
        ("2d 1y", 4),
    ];
    for (input, offset) in cases {
        let e = err(input);
        assert!(e.is_unknown_unit(), "{input:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{input:?}");
    }
}

#[test]
fn fractional_number() {
    let cases = [("1.5h", 1), ("1h 2.0m", 4), ("3.s", 1)];
    for (input, offset) in cases {
        let e = err(input);
        assert!(e.is_fractional(), "{input:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{input:?}");
    }
}

#[test]
fn duplicate_unit() {
    let cases = [("1h2h", 2), ("1m 1m", 3), ("1s1ms1ms", 5)];
    for (input, offset) in cases {
        let e = err(input);
        assert!(e.is_duplicate_unit(), "{input:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{input:?}");
    }
}

#[test]
fn out_of_order() {
    let cases = [("30m1h", 3), ("1ms 1s", 4), ("1h 1s 1m", 6), ("1s1d", 2)];
    for (input, offset) in cases {
        let e = err(input);
        assert!(e.is_out_of_order(), "{input:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{input:?}");
    }
}

#[test]
fn unexpected_character() {
    let cases = [
        ("-5s", 0),
        ("+5s", 0),
        ("h", 0),
        ("1h,30m", 2),
        ("1h-30m", 2),
        ("1h\t30m", 2),
        (".5s", 0),
        ("é1s", 0),
    ];
    for (input, offset) in cases {
        let e = err(input);
        assert!(e.is_unexpected_character(), "{input:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{input:?}");
    }
}

#[test]
fn error_display_and_debug() {
    let e = err("30m1h");
    assert_eq!(
        e.to_string(),
        "units must go from largest to smallest (at byte 3)"
    );
    assert!(format!("{e:?}").contains("OutOfOrder"));
}

#[test]
fn offset_can_slice_input() {
    let input = "1h 30µs";
    let e = err(input);
    assert_eq!(&input[e.offset()..], "µs");
}

#[test]
fn overflow() {
    let cases = [
        // Number itself does not fit in u64.
        ("99999999999999999999s", 0),
        // Single component overflows when converted to nanoseconds.
        ("213504d", 0),
        ("18446744074s", 0),
        // Sum overflows on the last component.
        ("213503d23h34m33s710ms", 16),
    ];
    for (input, offset) in cases {
        let e = err(input);
        assert!(e.is_overflow(), "{input:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{input:?}");
    }
}
