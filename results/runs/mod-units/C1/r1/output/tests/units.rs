//! Tests for the public API of the `units` crate.

use units::{Hours, Kilograms, Kilometers, Meters, MetersPerSecond, Newtons, Seconds};

/// Generates the tests shared by every unit, in a module named `$module`.
macro_rules! common_unit_tests {
    ($module:ident, $unit:ident, $symbol:literal) => {
        mod $module {
            use super::$unit;

            #[test]
            fn new_and_value_round_trip() {
                assert_eq!($unit::new(2.5).value(), 2.5);
            }

            #[test]
            fn add() {
                assert_eq!($unit::new(1.5) + $unit::new(2.0), $unit::new(3.5));
            }

            #[test]
            fn sub() {
                assert_eq!($unit::new(5.0) - $unit::new(2.0), $unit::new(3.0));
            }

            #[test]
            fn mul_by_scalar() {
                assert_eq!($unit::new(1.5) * 4.0, $unit::new(6.0));
            }

            #[test]
            fn div_by_scalar() {
                assert_eq!($unit::new(6.0) / 4.0, $unit::new(1.5));
            }

            #[test]
            fn eq() {
                assert!($unit::new(1.0) == $unit::new(1.0));
                assert!($unit::new(1.0) != $unit::new(2.0));
            }

            #[test]
            fn ordering() {
                assert!($unit::new(1.0) < $unit::new(2.0));
                assert!($unit::new(2.0) > $unit::new(1.0));
            }

            #[test]
            fn display() {
                assert_eq!($unit::new(3.5).to_string(), concat!("3.5 ", $symbol));
            }

            #[test]
            fn display_honors_precision() {
                assert_eq!(
                    format!("{:.2}", $unit::new(1.0 / 3.0)),
                    concat!("0.33 ", $symbol),
                );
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
}

#[test]
fn seconds_times_meters_per_second_is_meters() {
    let distance: Meters = Seconds::new(20.0) * MetersPerSecond::new(5.0);
    assert_eq!(distance, Meters::new(100.0));
}

#[test]
fn kilometers_into_meters() {
    assert_eq!(Meters::from(Kilometers::new(1.5)), Meters::new(1500.0));
}

#[test]
fn meters_into_kilometers() {
    let km: Kilometers = Meters::new(250.0).into();
    assert_eq!(km, Kilometers::new(0.25));
}

#[test]
fn hours_into_seconds() {
    assert_eq!(Seconds::from(Hours::new(2.0)), Seconds::new(7200.0));
}

#[test]
fn seconds_into_hours() {
    let hours: Hours = Seconds::new(5400.0).into();
    assert_eq!(hours, Hours::new(1.5));
}

#[test]
fn units_are_copy() {
    let a = Meters::new(1.0);
    let b = a;
    assert_eq!(a + b, Meters::new(2.0));
}
