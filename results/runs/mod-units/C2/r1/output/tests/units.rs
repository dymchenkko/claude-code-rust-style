//! Integration tests for the public API of `units`.

#![allow(
    clippy::float_cmp,
    reason = "tests compare exactly representable values"
)]

use units::{Hours, Kilograms, Kilometers, Meters, MetersPerSecond, Newtons, Seconds};

/// Exercises the operations every unit must support.
macro_rules! common_unit_tests {
    ($module:ident, $unit:ident, $symbol:literal) => {
        mod $module {
            use super::$unit;

            #[test]
            fn new_and_value_round_trip() {
                assert_eq!($unit::new(4.25).value(), 4.25);
            }

            #[test]
            fn add_and_sub() {
                assert_eq!($unit::new(1.5) + $unit::new(2.0), $unit::new(3.5));
                assert_eq!($unit::new(5.0) - $unit::new(2.0), $unit::new(3.0));
            }

            #[test]
            fn comparisons() {
                assert!($unit::new(1.0) == $unit::new(1.0));
                assert!($unit::new(1.0) != $unit::new(2.0));
                assert!($unit::new(1.0) < $unit::new(2.0));
                assert!($unit::new(3.0) > $unit::new(2.0));
            }

            #[test]
            fn scale_by_f64() {
                assert_eq!($unit::new(3.0) * 2.0, $unit::new(6.0));
                assert_eq!($unit::new(3.0) / 2.0, $unit::new(1.5));
            }

            #[test]
            fn display() {
                assert_eq!($unit::new(3.5).to_string(), concat!("3.5 ", $symbol));
                assert_eq!(format!("{:.2}", $unit::new(1.0)), concat!("1.00 ", $symbol));
                assert_eq!($unit::SYMBOL, $symbol);
            }
        }
    };
}

common_unit_tests!(meters, Meters, "m");
common_unit_tests!(kilometers, Kilometers, "km");
common_unit_tests!(seconds, Seconds, "s");
common_unit_tests!(hours, Hours, "h");
common_unit_tests!(meters_per_second, MetersPerSecond, "m/s");
common_unit_tests!(kilograms, Kilograms, "kg");
common_unit_tests!(newtons, Newtons, "N");

#[test]
fn meters_divided_by_seconds_is_meters_per_second() {
    let speed: MetersPerSecond = Meters::new(100.0) / Seconds::new(20.0);
    assert_eq!(speed, MetersPerSecond::new(5.0));
}

#[test]
fn meters_per_second_times_seconds_is_meters() {
    let distance: Meters = MetersPerSecond::new(5.0) * Seconds::new(20.0);
    assert_eq!(distance, Meters::new(100.0));

    let distance: Meters = Seconds::new(20.0) * MetersPerSecond::new(5.0);
    assert_eq!(distance, Meters::new(100.0));
}

#[test]
fn kilometers_meters_conversion() {
    assert_eq!(Meters::from(Kilometers::new(1.5)), Meters::new(1500.0));
    assert_eq!(Kilometers::from(Meters::new(2500.0)), Kilometers::new(2.5));

    let meters: Meters = Kilometers::new(3.0).into();
    assert_eq!(meters, Meters::new(3000.0));
}

#[test]
fn hours_seconds_conversion() {
    assert_eq!(Seconds::from(Hours::new(2.0)), Seconds::new(7200.0));
    assert_eq!(Hours::from(Seconds::new(5400.0)), Hours::new(1.5));

    let hours: Hours = Seconds::new(1800.0).into();
    assert_eq!(hours, Hours::new(0.5));
}

#[test]
fn reachable_from_crate_root() {
    let _ = units::Meters::new(1.0);
    let _ = units::Kilometers::new(1.0);
    let _ = units::Seconds::new(1.0);
    let _ = units::Hours::new(1.0);
    let _ = units::MetersPerSecond::new(1.0);
    let _ = units::Kilograms::new(1.0);
    let _ = units::Newtons::new(1.0);
}
