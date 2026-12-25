//! Integration tests for the `units` crate.

use units::{Hours, Kilograms, Kilometers, Meters, MetersPerSecond, Newtons, Seconds};

/// Generates the tests shared by every unit.
macro_rules! unit_tests {
    ($($module:ident: $unit:ident, $symbol:literal;)*) => {
        $(
            mod $module {
                use super::$unit;

                #[test]
                fn new_and_value_round_trip() {
                    assert_eq!($unit::new(3.5).value(), 3.5);
                }

                #[test]
                fn add() {
                    assert_eq!($unit::new(1.5) + $unit::new(2.0), $unit::new(3.5));
                }

                #[test]
                fn sub() {
                    assert_eq!($unit::new(5.0) - $unit::new(1.5), $unit::new(3.5));
                }

                #[test]
                fn mul_by_f64() {
                    assert_eq!($unit::new(1.75) * 2.0, $unit::new(3.5));
                }

                #[test]
                fn div_by_f64() {
                    assert_eq!($unit::new(7.0) / 2.0, $unit::new(3.5));
                }

                #[test]
                fn eq() {
                    assert!($unit::new(3.5) == $unit::new(3.5));
                    assert!($unit::new(3.5) != $unit::new(4.0));
                }

                #[test]
                fn ordering() {
                    assert!($unit::new(1.0) < $unit::new(2.0));
                    assert!($unit::new(2.0) > $unit::new(1.0));
                    assert!($unit::new(1.0) >= $unit::new(1.0));
                    assert!($unit::new(1.0) <= $unit::new(1.0));
                }

                #[test]
                fn display() {
                    assert_eq!($unit::new(3.5).to_string(), concat!("3.5 ", $symbol));
                }

                #[test]
                fn display_respects_precision() {
                    assert_eq!(
                        format!("{:.2}", $unit::new(1.23456)),
                        concat!("1.23 ", $symbol)
                    );
                }
            }
        )*
    };
}

unit_tests! {
    meters: Meters, "m";
    kilometers: Kilometers, "km";
    seconds: Seconds, "s";
    hours: Hours, "h";
    meters_per_second: MetersPerSecond, "m/s";
    kilograms: Kilograms, "kg";
    newtons: Newtons, "N";
}

#[test]
fn meters_div_seconds_gives_meters_per_second() {
    let speed: MetersPerSecond = Meters::new(100.0) / Seconds::new(20.0);
    assert_eq!(speed, MetersPerSecond::new(5.0));
}

#[test]
fn meters_per_second_mul_seconds_gives_meters() {
    let distance: Meters = MetersPerSecond::new(5.0) * Seconds::new(20.0);
    assert_eq!(distance, Meters::new(100.0));
}

#[test]
fn kilometers_into_meters() {
    assert_eq!(Meters::from(Kilometers::new(2.5)), Meters::new(2500.0));
}

#[test]
fn meters_into_kilometers() {
    assert_eq!(Kilometers::from(Meters::new(2500.0)), Kilometers::new(2.5));
}

#[test]
fn hours_into_seconds() {
    let seconds: Seconds = Hours::new(1.5).into();
    assert_eq!(seconds, Seconds::new(5400.0));
}

#[test]
fn seconds_into_hours() {
    let hours: Hours = Seconds::new(5400.0).into();
    assert_eq!(hours, Hours::new(1.5));
}

#[test]
fn modules_also_export_units() {
    assert_eq!(units::length::Meters::new(1.0), Meters::new(1.0));
    assert_eq!(units::time::Seconds::new(1.0), Seconds::new(1.0));
}
