//! Tests for the public API of the `units` crate.

use units::{Hours, Kilograms, Kilometers, Meters, MetersPerSecond, Newtons, Seconds};

/// Generates the same set of tests for each unit that shares the common API.
macro_rules! common_unit_tests {
    ($($module:ident: $unit:ident, $symbol:literal;)*) => {
        $(
            mod $module {
                use super::*;

                #[test]
                fn new_and_value_round_trip() {
                    assert_eq!($unit::new(3.5).value(), 3.5);
                }

                #[test]
                fn add_and_sub() {
                    assert_eq!($unit::new(1.5) + $unit::new(2.0), $unit::new(3.5));
                    assert_eq!($unit::new(5.0) - $unit::new(2.0), $unit::new(3.0));
                }

                #[test]
                fn compare() {
                    assert!($unit::new(1.0) == $unit::new(1.0));
                    assert!($unit::new(1.0) != $unit::new(2.0));
                    assert!($unit::new(1.0) < $unit::new(2.0));
                    assert!($unit::new(2.0) > $unit::new(1.0));
                }

                #[test]
                fn scale_by_f64() {
                    assert_eq!($unit::new(3.0) * 2.0, $unit::new(6.0));
                    assert_eq!($unit::new(3.0) / 2.0, $unit::new(1.5));
                }

                #[test]
                fn display() {
                    assert_eq!($unit::new(3.5).to_string(), concat!("3.5 ", $symbol));
                }
            }
        )*
    };
}

common_unit_tests! {
    meters: Meters, "m";
    kilometers: Kilometers, "km";
    seconds: Seconds, "s";
    hours: Hours, "h";
    meters_per_second: MetersPerSecond, "m/s";
    kilograms: Kilograms, "kg";
    newtons: Newtons, "N";
}

#[test]
fn display_respects_precision() {
    assert_eq!(format!("{:.2}", Meters::new(1.0 / 3.0)), "0.33 m");
}

#[test]
fn meters_divided_by_seconds_is_meters_per_second() {
    let speed: MetersPerSecond = Meters::new(100.0) / Seconds::new(20.0);
    assert_eq!(speed, MetersPerSecond::new(5.0));
}

#[test]
fn meters_per_second_times_seconds_is_meters() {
    let distance: Meters = MetersPerSecond::new(5.0) * Seconds::new(20.0);
    assert_eq!(distance, Meters::new(100.0));
}

#[test]
fn kilometers_to_meters() {
    assert_eq!(Meters::from(Kilometers::new(1.5)), Meters::new(1500.0));
}

#[test]
fn meters_to_kilometers() {
    assert_eq!(Kilometers::from(Meters::new(1500.0)), Kilometers::new(1.5));
}

#[test]
fn hours_to_seconds() {
    assert_eq!(Seconds::from(Hours::new(2.0)), Seconds::new(7200.0));
}

#[test]
fn seconds_to_hours() {
    let hours: Hours = Seconds::new(5400.0).into();
    assert_eq!(hours, Hours::new(1.5));
}
