//! Integration tests for the `units` crate.

#![expect(clippy::float_cmp, reason = "test values are exactly representable")]

use units::{Hours, Kilograms, Kilometers, Meters, MetersPerSecond, Newtons, Seconds};

/// Generates the common-behavior tests for one unit.
macro_rules! unit_tests {
    ($module:ident, $unit:ident, $symbol:literal) => {
        mod $module {
            use super::$unit;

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
                assert_eq!($unit::new(2.0), $unit::new(2.0));
                assert_ne!($unit::new(2.0), $unit::new(3.0));
                assert!($unit::new(1.0) < $unit::new(2.0));
                assert!($unit::new(3.0) > $unit::new(2.0));
            }

            #[test]
            fn scale_by_f64() {
                assert_eq!($unit::new(2.0) * 3.0, $unit::new(6.0));
                assert_eq!($unit::new(6.0) / 4.0, $unit::new(1.5));
            }

            #[test]
            fn display() {
                assert_eq!($unit::new(3.5).to_string(), concat!("3.5 ", $symbol));
                assert_eq!($unit::new(-2.0).to_string(), concat!("-2 ", $symbol));
                assert_eq!(format!("{:.2}", $unit::new(1.0)), concat!("1.00 ", $symbol));
                assert_eq!($unit::SYMBOL, $symbol);
            }

            #[test]
            fn default_is_zero() {
                assert_eq!($unit::default(), $unit::new(0.0));
            }
        }
    };
}

unit_tests!(meters, Meters, "m");
unit_tests!(kilometers, Kilometers, "km");
unit_tests!(seconds, Seconds, "s");
unit_tests!(hours, Hours, "h");
unit_tests!(meters_per_second, MetersPerSecond, "m/s");
unit_tests!(kilograms, Kilograms, "kg");
unit_tests!(newtons, Newtons, "N");

#[test]
fn meters_divided_by_seconds_is_meters_per_second() {
    let speed: MetersPerSecond = Meters::new(100.0) / Seconds::new(8.0);
    assert_eq!(speed, MetersPerSecond::new(12.5));
}

#[test]
fn meters_per_second_times_seconds_is_meters() {
    let distance: Meters = MetersPerSecond::new(12.5) * Seconds::new(8.0);
    assert_eq!(distance, Meters::new(100.0));
}

#[test]
fn kilometers_to_meters() {
    assert_eq!(Meters::from(Kilometers::new(1.5)), Meters::new(1500.0));
    let m: Meters = Kilometers::new(2.0).into();
    assert_eq!(m, Meters::new(2000.0));
}

#[test]
fn meters_to_kilometers() {
    assert_eq!(Kilometers::from(Meters::new(250.0)), Kilometers::new(0.25));
}

#[test]
fn hours_to_seconds() {
    assert_eq!(Seconds::from(Hours::new(2.0)), Seconds::new(7200.0));
}

#[test]
fn seconds_to_hours() {
    assert_eq!(Hours::from(Seconds::new(5400.0)), Hours::new(1.5));
}

#[test]
fn mixed_units_after_conversion() {
    let total = Meters::new(500.0) + Kilometers::new(1.0).into();
    assert_eq!(total, Meters::new(1500.0));

    let speed = Meters::from(Kilometers::new(36.0)) / Seconds::from(Hours::new(1.0));
    assert_eq!(speed, MetersPerSecond::new(10.0));
}
