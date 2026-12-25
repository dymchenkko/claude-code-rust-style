//! Same-unit arithmetic, scaling, comparison and display.

#![expect(
    clippy::float_cmp,
    reason = "inputs are chosen so results are exactly representable"
)]

use units::{Hours, Kilograms, Kilometers, Meters, MetersPerSecond, Newtons, Seconds};

#[test]
fn value_returns_constructed_number() {
    assert_eq!(Meters::new(-2.25).value(), -2.25);
    assert_eq!(Newtons::new(0.0).value(), 0.0);
}

#[test]
fn add_and_sub_combine_values() {
    assert_eq!(Meters::new(1.5) + Meters::new(2.0), Meters::new(3.5));
    assert_eq!(Seconds::new(10.0) - Seconds::new(12.5), Seconds::new(-2.5));
    assert_eq!(
        Kilograms::new(70.0) + Kilograms::new(5.0),
        Kilograms::new(75.0)
    );
}

#[test]
fn scaling_by_f64_keeps_unit() {
    assert_eq!(Newtons::new(4.0) * 2.5, Newtons::new(10.0));
    assert_eq!(Hours::new(3.0) / 2.0, Hours::new(1.5));
    assert_eq!(MetersPerSecond::new(9.0) / 3.0, MetersPerSecond::new(3.0));
}

#[test]
fn comparisons_order_by_value() {
    assert!(Meters::new(1.0) < Meters::new(2.0));
    assert!(Kilometers::new(5.0) > Kilometers::new(-5.0));
    assert!(Seconds::new(3.0) == Seconds::new(3.0));
    assert!(Kilograms::new(3.0) != Kilograms::new(3.1));
}

#[test]
fn nan_is_not_equal_to_itself() {
    let nan = Meters::new(f64::NAN);
    assert_ne!(nan, nan);
    assert!(nan.partial_cmp(&Meters::new(0.0)).is_none());
}

#[test]
fn display_appends_symbol() {
    assert_eq!(Meters::new(3.5).to_string(), "3.5 m");
    assert_eq!(Kilometers::new(2.0).to_string(), "2 km");
    assert_eq!(Seconds::new(0.25).to_string(), "0.25 s");
    assert_eq!(Hours::new(1.0).to_string(), "1 h");
    assert_eq!(MetersPerSecond::new(-4.0).to_string(), "-4 m/s");
    assert_eq!(Kilograms::new(80.0).to_string(), "80 kg");
    assert_eq!(Newtons::new(9.81).to_string(), "9.81 N");
}

#[test]
fn display_applies_format_flags_to_number() {
    assert_eq!(format!("{:.2}", Meters::new(1.0 / 3.0)), "0.33 m");
    assert_eq!(format!("{:6.1}", Newtons::new(2.0)), "   2.0 N");
}
