#[macro_use]
mod support;

use std::time::Duration;

use durparse::parse_duration;

#[test]
fn single_components() {
    assert_eq!(v!(parse_duration("90s")), Duration::from_secs(90));
    assert_eq!(v!(parse_duration("250ms")), Duration::from_millis(250));
    assert_eq!(v!(parse_duration("3d")), Duration::from_secs(3 * 86_400));
    assert_eq!(v!(parse_duration("0m")), Duration::ZERO);
}

#[test]
fn combined_components() {
    assert_eq!(v!(parse_duration("1h30m")), Duration::from_secs(5_400));
    assert_eq!(v!(parse_duration("2d 4h")), Duration::from_secs(2 * 86_400 + 4 * 3_600));
    assert_eq!(v!(parse_duration("1m 1s 1ms")), Duration::from_millis(61_001));
}

#[test]
fn accepts_owned_string_by_reference() {
    let s = String::from("2h");
    assert_eq!(v!(parse_duration(&s)), Duration::from_secs(7_200));
}

#[test]
fn rejects_invalid_input() {
    for bad in ["", "   ", "10", "5x", "1h1h", "1m1h", "s", "1.5h", "h1", "99999999999999999999d", "300000d"] {
        assert!(failed!(parse_duration(bad)), "expected failure for {bad:?}");
    }
}
