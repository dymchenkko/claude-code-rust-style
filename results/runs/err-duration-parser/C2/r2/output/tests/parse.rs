//! Tests for the public API of `durparse`.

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

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;

#[test]
fn single_components() {
    assert_eq!(ok("90s"), Duration::from_secs(90));
    assert_eq!(ok("250ms"), Duration::from_millis(250));
    assert_eq!(ok("5m"), Duration::from_secs(300));
    assert_eq!(ok("3h"), Duration::from_secs(3 * HOUR));
    assert_eq!(ok("2d"), Duration::from_secs(2 * DAY));
    assert_eq!(ok("0s"), Duration::ZERO);
    assert_eq!(ok("007s"), Duration::from_secs(7));
}

#[test]
fn multiple_components() {
    assert_eq!(ok("1h30m"), Duration::from_secs(HOUR + 30 * 60));
    assert_eq!(ok("2d 4h"), Duration::from_secs(2 * DAY + 4 * HOUR));
    assert_eq!(ok("1h   30m"), Duration::from_secs(HOUR + 30 * 60));
    assert_eq!(ok("1m1s"), Duration::from_secs(61));
    assert_eq!(ok("1s500ms"), Duration::from_millis(1500));
    assert_eq!(
        ok("1d2h3m4s5ms"),
        Duration::from_millis(((DAY + 2 * HOUR + 3 * 60 + 4) * 1000) + 5)
    );
    assert_eq!(ok("1d 2h3m 4s 5ms"), ok("1d2h3m4s5ms"));
    // Units may be skipped as long as the order is kept.
    assert_eq!(ok("1d 5ms"), Duration::from_millis(DAY * 1000 + 5));
}

#[test]
fn empty_input() {
    let e = err("");
    assert!(e.is_empty_input());
    assert_eq!(e.offset(), 0);
}

#[test]
fn missing_unit() {
    for (input, offset) in [("90", 2), ("1h30", 4), ("5 m", 1), ("1h 2", 4), ("5,", 1)] {
        let e = err(input);
        assert!(e.is_missing_unit(), "{input:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{input:?}");
    }
}

#[test]
fn unknown_unit() {
    for (input, offset) in [
        ("5x", 1),
        ("5sec", 1),
        ("5H", 1),
        ("1h5hm", 3),
        ("5µs", 1),
        ("1h 5w", 4),
    ] {
        let e = err(input);
        assert!(e.is_unknown_unit(), "{input:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{input:?}");
    }
}

#[test]
fn fractional_number() {
    for (input, offset) in [("1.5h", 1), ("1h 0.5m", 4), (".5s", 0), ("1.h", 1)] {
        let e = err(input);
        assert!(e.is_fractional_number(), "{input:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{input:?}");
    }
}

#[test]
fn duplicate_unit() {
    for (input, offset) in [("1h2h", 2), ("1h 30m 2h", 7), ("1s 1s", 3)] {
        let e = err(input);
        assert!(
            e.is_duplicate_unit() || e.is_unit_out_of_order(),
            "{input:?}: {e:?}"
        );
        assert_eq!(e.offset(), offset, "{input:?}");
    }
    assert!(err("1h2h").is_duplicate_unit());
    assert!(err("1s 1s").is_duplicate_unit());
    // A repeat after a smaller unit is reported as out of order.
    assert!(err("1h 30m 2h").is_unit_out_of_order());
}

#[test]
fn unit_out_of_order() {
    for (input, offset) in [("30m1h", 3), ("1ms 1s", 4), ("1h 1d", 3)] {
        let e = err(input);
        assert!(e.is_unit_out_of_order(), "{input:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{input:?}");
    }
}

#[test]
fn unexpected_character() {
    for (input, offset) in [
        ("-5s", 0),
        ("h", 0),
        (" 5s", 0),
        ("5s ", 2),
        ("1h,30m", 2),
        ("1h\t30m", 2),
        ("1h+30m", 2),
        ("   ", 0),
    ] {
        let e = err(input);
        assert!(e.is_unexpected_character(), "{input:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{input:?}");
    }
}

#[test]
fn overflow() {
    // u64::MAX nanoseconds is 18_446_744_073_709_551_615.
    assert_eq!(
        ok("18446744073709ms"),
        Duration::from_millis(18_446_744_073_709)
    );
    assert_eq!(ok("213503d"), Duration::from_secs(213_503 * DAY));

    for (input, offset) in [
        ("18446744073710ms", 0),
        ("213504d", 0),
        ("213503d 23h 59m", 12),
        ("99999999999999999999999s", 0),
        ("1h 99999999999999999999999s", 3),
    ] {
        let e = err(input);
        assert!(e.is_overflow(), "{input:?}: {e:?}");
        assert_eq!(e.offset(), offset, "{input:?}");
    }
}

#[test]
fn exactly_one_kind_is_reported() {
    let e = err("5x");
    let kinds = [
        e.is_empty_input(),
        e.is_unexpected_character(),
        e.is_missing_unit(),
        e.is_unknown_unit(),
        e.is_fractional_number(),
        e.is_duplicate_unit(),
        e.is_unit_out_of_order(),
        e.is_overflow(),
    ];
    assert_eq!(kinds.iter().filter(|&&k| k).count(), 1);
}

#[test]
fn offsets_are_char_boundaries() {
    for input in ["5µs", "1h é", "é", "1hé"] {
        let e = err(input);
        assert!(e.offset() <= input.len());
        assert!(input.is_char_boundary(e.offset()), "{input:?}: {e:?}");
    }
}

#[test]
fn display_includes_offset_and_kind() {
    assert_eq!(
        err("1h30x").to_string(),
        "invalid duration at byte 4: unknown unit"
    );
    assert_eq!(
        err("").to_string(),
        "invalid duration at byte 0: input is empty"
    );
}

#[test]
fn error_is_send_sync_static() {
    fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_traits::<ParseError>();
}
