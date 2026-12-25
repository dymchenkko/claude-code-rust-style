use units::prelude::*;

#[test]
fn new_and_value() {
    assert_eq!(Meters::new(3.5).value(), 3.5);
    assert_eq!(Kilometers::new(1.0).value(), 1.0);
    assert_eq!(Seconds::new(2.0).value(), 2.0);
    assert_eq!(Hours::new(4.0).value(), 4.0);
    assert_eq!(MetersPerSecond::new(5.0).value(), 5.0);
    assert_eq!(Kilograms::new(70.0).value(), 70.0);
    assert_eq!(Newtons::new(9.8).value(), 9.8);
}

#[test]
fn reachable_from_crate_root() {
    let _: units::Meters = units::Meters::new(1.0);
    let _: units::Kilometers = units::Kilometers::new(1.0);
    let _: units::Seconds = units::Seconds::new(1.0);
    let _: units::Hours = units::Hours::new(1.0);
    let _: units::MetersPerSecond = units::MetersPerSecond::new(1.0);
    let _: units::Kilograms = units::Kilograms::new(1.0);
    let _: units::Newtons = units::Newtons::new(1.0);
}

#[test]
fn add_and_sub_same_unit() {
    assert_eq!(Meters::new(1.5) + Meters::new(2.0), Meters::new(3.5));
    assert_eq!(Meters::new(5.0) - Meters::new(2.0), Meters::new(3.0));
    assert_eq!(Hours::new(1.0) + Hours::new(2.0), Hours::new(3.0));
    assert_eq!(Kilograms::new(3.0) - Kilograms::new(1.0), Kilograms::new(2.0));
    assert_eq!(Newtons::new(1.0) + Newtons::new(1.0), Newtons::new(2.0));
}

#[test]
fn compare_same_unit() {
    assert!(Meters::new(1.0) < Meters::new(2.0));
    assert!(Seconds::new(3.0) > Seconds::new(2.0));
    assert!(Newtons::new(1.0) == Newtons::new(1.0));
    assert!(Kilograms::new(1.0) != Kilograms::new(2.0));
    assert!(MetersPerSecond::new(2.0) <= MetersPerSecond::new(2.0));
}

#[test]
fn scale_by_f64() {
    let m: Meters = Meters::new(2.0) * 3.0;
    assert_eq!(m, Meters::new(6.0));
    let s: Seconds = Seconds::new(9.0) / 3.0;
    assert_eq!(s, Seconds::new(3.0));
    assert_eq!(Newtons::new(4.0) / 2.0, Newtons::new(2.0));
    assert_eq!(Kilometers::new(1.5) * 2.0, Kilometers::new(3.0));
}

#[test]
fn display() {
    assert_eq!(Meters::new(3.5).to_string(), "3.5 m");
    assert_eq!(Kilometers::new(2.0).to_string(), "2 km");
    assert_eq!(Seconds::new(1.25).to_string(), "1.25 s");
    assert_eq!(Hours::new(3.0).to_string(), "3 h");
    assert_eq!(MetersPerSecond::new(12.5).to_string(), "12.5 m/s");
    assert_eq!(Kilograms::new(70.0).to_string(), "70 kg");
    assert_eq!(Newtons::new(-9.8).to_string(), "-9.8 N");
}

#[test]
fn display_respects_precision() {
    assert_eq!(format!("{:.2}", Meters::new(3.5)), "3.50 m");
}

#[test]
fn velocity_from_distance_and_time() {
    let v: MetersPerSecond = Meters::new(100.0) / Seconds::new(20.0);
    assert_eq!(v, MetersPerSecond::new(5.0));
}

#[test]
fn distance_from_velocity_and_time() {
    let d: Meters = MetersPerSecond::new(5.0) * Seconds::new(20.0);
    assert_eq!(d, Meters::new(100.0));
}

#[test]
fn length_conversions() {
    assert_eq!(Meters::from(Kilometers::new(1.5)), Meters::new(1500.0));
    assert_eq!(Kilometers::from(Meters::new(2500.0)), Kilometers::new(2.5));
    let m: Meters = Kilometers::new(3.0).into();
    assert_eq!(m, Meters::new(3000.0));
}

#[test]
fn time_conversions() {
    assert_eq!(Seconds::from(Hours::new(2.0)), Seconds::new(7200.0));
    assert_eq!(Hours::from(Seconds::new(5400.0)), Hours::new(1.5));
    let s: Seconds = Hours::new(0.5).into();
    assert_eq!(s, Seconds::new(1800.0));
}

#[test]
fn units_are_copy() {
    let m = Meters::new(1.0);
    let n = m;
    assert_eq!(m + n, Meters::new(2.0));
}
