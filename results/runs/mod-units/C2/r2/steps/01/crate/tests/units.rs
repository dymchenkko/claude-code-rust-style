//! Behavior shared by every unit.

#![allow(
    clippy::float_cmp,
    reason = "test values are exactly representable, so exact comparison is intended"
)]

use units::{Hours, Kilograms, Kilometers, Meters, MetersPerSecond, Newtons, Seconds};

/// Generates the common test suite for one unit.
macro_rules! common_unit_tests {
    ($module:ident, $unit:ty, $symbol:literal) => {
        mod $module {
            use super::*;

            #[test]
            fn new_and_value() {
                assert_eq!(<$unit>::new(4.25).value(), 4.25);
            }

            #[test]
            fn add_and_sub() {
                assert_eq!(<$unit>::new(1.5) + <$unit>::new(2.0), <$unit>::new(3.5));
                assert_eq!(<$unit>::new(5.0) - <$unit>::new(2.0), <$unit>::new(3.0));
            }

            #[test]
            fn scale_by_f64() {
                assert_eq!(<$unit>::new(1.5) * 2.0, <$unit>::new(3.0));
                assert_eq!(<$unit>::new(3.0) / 2.0, <$unit>::new(1.5));
            }

            #[test]
            fn compare() {
                assert!(<$unit>::new(1.0) < <$unit>::new(2.0));
                assert!(<$unit>::new(2.0) > <$unit>::new(1.0));
                assert_eq!(<$unit>::new(1.0), <$unit>::new(1.0));
                assert_ne!(<$unit>::new(1.0), <$unit>::new(2.0));
            }

            #[test]
            fn display() {
                assert_eq!(<$unit>::new(3.5).to_string(), concat!("3.5 ", $symbol));
                assert_eq!(
                    format!("{:.2}", <$unit>::new(1.0)),
                    concat!("1.00 ", $symbol)
                );
                assert_eq!(<$unit>::SYMBOL, $symbol);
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
fn module_and_root_paths_are_the_same_type() {
    let m: units::length::Meters = units::Meters::new(1.0);
    assert_eq!(m, units::Meters::new(1.0));
}
