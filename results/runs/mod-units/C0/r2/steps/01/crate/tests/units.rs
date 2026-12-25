use units::prelude::*;

/// Runs the same checks of the common operations against every unit.
macro_rules! common_unit_tests {
    ($($test:ident: $unit:ty, $symbol:literal;)*) => {$(
        #[test]
        fn $test() {
            let a = <$unit>::new(6.0);
            let b = <$unit>::new(2.0);

            assert_eq!(a.value(), 6.0);
            assert_eq!(a + b, <$unit>::new(8.0));
            assert_eq!(a - b, <$unit>::new(4.0));
            assert_eq!(a * 1.5, <$unit>::new(9.0));
            assert_eq!(a / 4.0, <$unit>::new(1.5));

            assert!(a == <$unit>::new(6.0));
            assert!(a != b);
            assert!(b < a);
            assert!(a > b);

            assert_eq!(<$unit>::new(3.5).to_string(), concat!("3.5 ", $symbol));
            assert_eq!(<$unit>::SYMBOL, $symbol);
        }
    )*};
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
fn reachable_from_crate_root_and_modules() {
    let _: units::Meters = units::length::Meters::new(1.0);
    let _: units::Kilometers = units::length::Kilometers::new(1.0);
    let _: units::Seconds = units::time::Seconds::new(1.0);
    let _: units::Hours = units::time::Hours::new(1.0);
    let _: units::MetersPerSecond = units::velocity::MetersPerSecond::new(1.0);
    let _: units::Kilograms = units::mass::Kilograms::new(1.0);
    let _: units::Newtons = units::force::Newtons::new(1.0);
}

#[test]
fn display_respects_format_precision() {
    assert_eq!(format!("{:.2}", Meters::new(1.0 / 3.0)), "0.33 m");
    assert_eq!(Newtons::new(-2.0).to_string(), "-2 N");
}

#[test]
fn meters_divided_by_seconds_is_meters_per_second() {
    let v: MetersPerSecond = Meters::new(100.0) / Seconds::new(20.0);
    assert_eq!(v, MetersPerSecond::new(5.0));
}

#[test]
fn meters_per_second_times_seconds_is_meters() {
    let d: Meters = MetersPerSecond::new(5.0) * Seconds::new(3.0);
    assert_eq!(d, Meters::new(15.0));
}

#[test]
fn kilometers_meters_conversions() {
    assert_eq!(Meters::from(Kilometers::new(2.5)), Meters::new(2500.0));
    assert_eq!(Kilometers::from(Meters::new(750.0)), Kilometers::new(0.75));
    let m: Meters = Kilometers::new(1.0).into();
    assert_eq!(m, Meters::new(1000.0));
}

#[test]
fn hours_seconds_conversions() {
    assert_eq!(Seconds::from(Hours::new(2.0)), Seconds::new(7200.0));
    assert_eq!(Hours::from(Seconds::new(1800.0)), Hours::new(0.5));
    let s: Seconds = Hours::new(1.0).into();
    assert_eq!(s, Seconds::new(3600.0));
}

#[test]
fn conversions_compose_with_derived_units() {
    let d: Meters = Kilometers::new(36.0).into();
    let t: Seconds = Hours::new(1.0).into();
    assert_eq!(d / t, MetersPerSecond::new(10.0));
}
