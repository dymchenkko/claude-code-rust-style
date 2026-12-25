use units::prelude::*;

/// Runs the same-unit behaviour checks against every unit type.
macro_rules! common_tests {
    ($($module:ident: $ty:ident => $symbol:literal),* $(,)?) => {$(
        mod $module {
            use super::*;

            #[test]
            fn new_and_value() {
                assert_eq!($ty::new(3.5).value(), 3.5);
            }

            #[test]
            fn add_and_sub() {
                assert_eq!($ty::new(1.5) + $ty::new(2.0), $ty::new(3.5));
                assert_eq!($ty::new(5.0) - $ty::new(2.0), $ty::new(3.0));
                let mut q = $ty::new(1.0);
                q += $ty::new(2.0);
                q -= $ty::new(0.5);
                assert_eq!(q, $ty::new(2.5));
                assert_eq!(-$ty::new(1.0), $ty::new(-1.0));
            }

            #[test]
            fn compare() {
                assert!($ty::new(1.0) == $ty::new(1.0));
                assert!($ty::new(1.0) != $ty::new(2.0));
                assert!($ty::new(1.0) < $ty::new(2.0));
                assert!($ty::new(2.0) > $ty::new(1.0));
            }

            #[test]
            fn scale_by_f64() {
                let doubled: $ty = $ty::new(1.5) * 2.0;
                let halved: $ty = $ty::new(3.0) / 2.0;
                assert_eq!(doubled, $ty::new(3.0));
                assert_eq!(halved, $ty::new(1.5));
            }

            #[test]
            fn display() {
                assert_eq!($ty::new(3.5).to_string(), concat!("3.5 ", $symbol));
                assert_eq!(format!("{:.2}", $ty::new(1.0)), concat!("1.00 ", $symbol));
                assert_eq!($ty::SYMBOL, $symbol);
            }
        }
    )*};
}

common_tests! {
    meters: Meters => "m",
    kilometers: Kilometers => "km",
    seconds: Seconds => "s",
    hours: Hours => "h",
    meters_per_second: MetersPerSecond => "m/s",
    kilograms: Kilograms => "kg",
    newtons: Newtons => "N",
}

#[test]
fn readme_example_prints() {
    assert_eq!(Meters::new(3.5).to_string(), "3.5 m");
}

#[test]
fn crate_root_paths() {
    let _: units::Meters = units::length::Meters::new(1.0);
    let _: units::MetersPerSecond = units::velocity::MetersPerSecond::new(1.0);
}

#[test]
fn meters_over_seconds_is_velocity() {
    let v: MetersPerSecond = Meters::new(100.0) / Seconds::new(4.0);
    assert_eq!(v, MetersPerSecond::new(25.0));
}

#[test]
fn velocity_times_seconds_is_meters() {
    let d: Meters = MetersPerSecond::new(25.0) * Seconds::new(4.0);
    assert_eq!(d, Meters::new(100.0));
}

#[test]
fn kilometers_meters_conversion() {
    assert_eq!(Meters::from(Kilometers::new(1.5)), Meters::new(1500.0));
    assert_eq!(Kilometers::from(Meters::new(2500.0)), Kilometers::new(2.5));
    let m: Meters = Kilometers::new(2.0).into();
    assert_eq!(m, Meters::new(2000.0));
}

#[test]
fn hours_seconds_conversion() {
    assert_eq!(Seconds::from(Hours::new(2.0)), Seconds::new(7200.0));
    assert_eq!(Hours::from(Seconds::new(1800.0)), Hours::new(0.5));
    let h: Hours = Seconds::new(3600.0).into();
    assert_eq!(h, Hours::new(1.0));
}
