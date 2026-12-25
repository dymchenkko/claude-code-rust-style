//! Behavioral tests for the public units API.

#![expect(
    clippy::float_cmp,
    reason = "test values are exactly representable, so exact comparison is intended"
)]

use std::cmp::Ordering;

use units::{Hours, Kilograms, Kilometers, Meters, MetersPerSecond, Newtons, Seconds};

#[test]
fn value_returns_constructed_number() {
    assert_eq!(Meters::new(-4.25).value(), -4.25);
    assert_eq!(Newtons::new(0.0).value(), 0.0);
}

#[test]
fn same_unit_addition_and_subtraction() {
    assert_eq!(Meters::new(1.5) + Meters::new(2.0), Meters::new(3.5));
    assert_eq!(Seconds::new(10.0) - Seconds::new(12.5), Seconds::new(-2.5));
    assert_eq!(
        Kilograms::new(3.0) + Kilograms::new(0.5),
        Kilograms::new(3.5)
    );
    assert_eq!(Newtons::new(9.0) - Newtons::new(4.0), Newtons::new(5.0));
}

#[test]
fn scaling_by_f64_keeps_unit() {
    let doubled: Kilometers = Kilometers::new(1.25) * 2.0;
    let halved: Hours = Hours::new(3.0) / 2.0;
    let quartered: MetersPerSecond = MetersPerSecond::new(10.0) / 4.0;

    assert_eq!(doubled, Kilometers::new(2.5));
    assert_eq!(halved, Hours::new(1.5));
    assert_eq!(quartered, MetersPerSecond::new(2.5));
}

#[test]
fn comparisons_order_by_value() {
    assert!(Meters::new(1.0) < Meters::new(2.0));
    assert!(Seconds::new(5.0) > Seconds::new(-5.0));
    assert!(Kilograms::new(1.0) != Kilograms::new(1.1));
    assert_eq!(
        Newtons::new(3.0).partial_cmp(&Newtons::new(3.0)),
        Some(Ordering::Equal)
    );
}

#[test]
fn nan_values_are_unordered() {
    let nan = Meters::new(f64::NAN);

    assert_ne!(nan, nan);
    assert!(nan.partial_cmp(&Meters::new(0.0)).is_none());
}

#[test]
fn display_shows_value_and_symbol() {
    assert_eq!(Meters::new(3.5).to_string(), "3.5 m");
    assert_eq!(Kilometers::new(2.0).to_string(), "2 km");
    assert_eq!(Seconds::new(0.25).to_string(), "0.25 s");
    assert_eq!(Hours::new(-1.5).to_string(), "-1.5 h");
    assert_eq!(MetersPerSecond::new(12.0).to_string(), "12 m/s");
    assert_eq!(Kilograms::new(70.2).to_string(), "70.2 kg");
    assert_eq!(Newtons::new(9.81).to_string(), "9.81 N");
}

#[test]
fn display_precision_applies_to_value() {
    assert_eq!(format!("{:.2}", Meters::new(1.0 / 3.0)), "0.33 m");
    assert_eq!(format!("{:.0}", Newtons::new(2.6)), "3 N");
}

#[test]
fn meters_divided_by_seconds_is_speed() {
    let speed: MetersPerSecond = Meters::new(100.0) / Seconds::new(9.58);

    assert!((speed.value() - 10.438_413_361_169_1).abs() < 1e-9);
}

#[test]
fn speed_times_seconds_is_meters() {
    let distance: Meters = MetersPerSecond::new(3.0) * Seconds::new(4.0);

    assert_eq!(distance, Meters::new(12.0));
}

#[test]
fn speed_round_trips_through_distance() {
    let distance = Meters::new(42.0);
    let time = Seconds::new(7.0);

    assert_eq!((distance / time) * time, distance);
}

#[test]
fn kilometers_and_meters_convert() {
    assert_eq!(Meters::from(Kilometers::new(1.5)), Meters::new(1500.0));
    assert_eq!(Kilometers::from(Meters::new(250.0)), Kilometers::new(0.25));

    let km: Kilometers = Meters::new(3000.0).into();
    assert_eq!(km, Kilometers::new(3.0));
}

#[test]
fn hours_and_seconds_convert() {
    assert_eq!(Seconds::from(Hours::new(2.0)), Seconds::new(7200.0));
    assert_eq!(Hours::from(Seconds::new(900.0)), Hours::new(0.25));

    let s: Seconds = Hours::new(0.5).into();
    assert_eq!(s, Seconds::new(1800.0));
}

#[test]
fn conversions_combine_with_speed() {
    // 36 km/h is exactly 10 m/s.
    let speed = Meters::from(Kilometers::new(36.0)) / Seconds::from(Hours::new(1.0));

    assert_eq!(speed, MetersPerSecond::new(10.0));
}
