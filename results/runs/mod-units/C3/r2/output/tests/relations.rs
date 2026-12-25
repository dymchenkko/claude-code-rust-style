//! Cross-unit operations and conversions.

use units::{Hours, Kilometers, Meters, MetersPerSecond, Seconds};

#[test]
fn distance_over_time_is_speed() {
    let speed: MetersPerSecond = Meters::new(100.0) / Seconds::new(8.0);
    assert_eq!(speed, MetersPerSecond::new(12.5));
}

#[test]
fn speed_times_time_is_distance() {
    let distance: Meters = MetersPerSecond::new(12.5) * Seconds::new(8.0);
    assert_eq!(distance, Meters::new(100.0));
}

#[test]
fn kilometers_convert_to_meters() {
    assert_eq!(Meters::from(Kilometers::new(1.5)), Meters::new(1500.0));
    assert_eq!(Kilometers::from(Meters::new(250.0)), Kilometers::new(0.25));
}

#[test]
fn hours_convert_to_seconds() {
    assert_eq!(Seconds::from(Hours::new(2.0)), Seconds::new(7200.0));
    assert_eq!(Hours::from(Seconds::new(900.0)), Hours::new(0.25));
}

#[test]
fn into_works_for_conversions() {
    let m: Meters = Kilometers::new(3.0).into();
    assert_eq!(m, Meters::new(3000.0));
}

#[test]
fn conversions_round_trip() {
    let km = Kilometers::new(42.195);
    assert!((Kilometers::from(Meters::from(km)) - km).value().abs() < 1e-12);

    let h = Hours::new(1.75);
    assert!((Hours::from(Seconds::from(h)) - h).value().abs() < 1e-12);
}

#[test]
fn speed_from_converted_units() {
    // 36 km in 1 h is 10 m/s.
    let speed = Meters::from(Kilometers::new(36.0)) / Seconds::from(Hours::new(1.0));
    assert_eq!(speed, MetersPerSecond::new(10.0));
}
