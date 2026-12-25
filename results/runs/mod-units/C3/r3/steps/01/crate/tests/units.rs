//! Behavioral tests for the public unit types.

#![expect(
    clippy::float_cmp,
    reason = "test values are exactly representable, so exact comparison is intended"
)]

use units::{Hours, Kilograms, Kilometers, Meters, MetersPerSecond, Newtons, Seconds};

#[test]
fn value_round_trips_through_new() {
    assert_eq!(Meters::new(-2.25).value(), -2.25);
    assert_eq!(Newtons::new(0.0).value(), 0.0);
}

#[test]
fn same_unit_addition_and_subtraction() {
    assert_eq!(Meters::new(1.5) + Meters::new(2.0), Meters::new(3.5));
    assert_eq!(Seconds::new(10.0) - Seconds::new(12.5), Seconds::new(-2.5));
    assert_eq!(
        Kilograms::new(3.0) + Kilograms::new(4.0),
        Kilograms::new(7.0)
    );
    assert_eq!(Hours::new(5.0) - Hours::new(1.5), Hours::new(3.5));

    let mut f = Newtons::new(1.0);
    f += Newtons::new(2.0);
    f -= Newtons::new(0.5);
    assert_eq!(f, Newtons::new(2.5));
    assert_eq!(-f, Newtons::new(-2.5));
}

#[test]
fn scaling_by_f64_keeps_unit() {
    assert_eq!(Kilometers::new(2.0) * 3.0, Kilometers::new(6.0));
    assert_eq!(MetersPerSecond::new(9.0) / 4.0, MetersPerSecond::new(2.25));
    assert_eq!(Newtons::new(5.0) * 0.0, Newtons::new(0.0));
}

#[test]
fn comparisons_order_by_value() {
    assert!(Meters::new(1.0) < Meters::new(1.5));
    assert!(Hours::new(2.0) > Hours::new(-2.0));
    assert!(Kilograms::new(1.0) == Kilograms::new(1.0));
    assert!(Seconds::new(1.0) != Seconds::new(1.0 + f64::EPSILON));
    assert!(Newtons::new(f64::NAN) != Newtons::new(f64::NAN));
}

#[test]
fn display_shows_value_and_symbol() {
    assert_eq!(Meters::new(3.5).to_string(), "3.5 m");
    assert_eq!(Kilometers::new(12.0).to_string(), "12 km");
    assert_eq!(Seconds::new(0.25).to_string(), "0.25 s");
    assert_eq!(Hours::new(-1.0).to_string(), "-1 h");
    assert_eq!(MetersPerSecond::new(343.0).to_string(), "343 m/s");
    assert_eq!(Kilograms::new(70.5).to_string(), "70.5 kg");
    assert_eq!(Newtons::new(9.81).to_string(), "9.81 N");
}

#[test]
fn display_applies_format_flags_to_value() {
    assert_eq!(format!("{:.2}", Meters::new(1.0 / 3.0)), "0.33 m");
    assert_eq!(format!("{:>6.1}", Newtons::new(2.0)), "   2.0 N");
}

#[test]
fn symbol_matches_display_suffix() {
    let pairs = [
        (Meters::new(1.0).to_string(), Meters::SYMBOL),
        (Kilometers::new(1.0).to_string(), Kilometers::SYMBOL),
        (Seconds::new(1.0).to_string(), Seconds::SYMBOL),
        (Hours::new(1.0).to_string(), Hours::SYMBOL),
        (
            MetersPerSecond::new(1.0).to_string(),
            MetersPerSecond::SYMBOL,
        ),
        (Kilograms::new(1.0).to_string(), Kilograms::SYMBOL),
        (Newtons::new(1.0).to_string(), Newtons::SYMBOL),
    ];
    for (rendered, symbol) in pairs {
        assert_eq!(rendered, format!("1 {symbol}"));
    }
}

#[test]
fn distance_over_time_is_velocity() {
    assert_eq!(
        Meters::new(100.0) / Seconds::new(8.0),
        MetersPerSecond::new(12.5)
    );
}

#[test]
fn velocity_times_time_is_distance() {
    assert_eq!(
        MetersPerSecond::new(3.0) * Seconds::new(4.0),
        Meters::new(12.0)
    );
    assert_eq!(
        Seconds::new(4.0) * MetersPerSecond::new(3.0),
        Meters::new(12.0)
    );
}

#[test]
fn velocity_round_trip_recovers_distance() {
    let d = Meters::new(42.0);
    let t = Seconds::new(6.0);
    assert_eq!((d / t) * t, d);
}

#[test]
fn kilometers_meters_conversion() {
    assert_eq!(Meters::from(Kilometers::new(1.5)), Meters::new(1_500.0));
    assert_eq!(Kilometers::from(Meters::new(250.0)), Kilometers::new(0.25));

    let km: Kilometers = Meters::new(3_000.0).into();
    assert_eq!(km, Kilometers::new(3.0));
}

#[test]
fn hours_seconds_conversion() {
    assert_eq!(Seconds::from(Hours::new(2.0)), Seconds::new(7_200.0));
    assert_eq!(Hours::from(Seconds::new(900.0)), Hours::new(0.25));

    let s: Seconds = Hours::new(0.5).into();
    assert_eq!(s, Seconds::new(1_800.0));
}

#[test]
fn conversions_are_inverse() {
    let km = Kilometers::new(7.25);
    assert_eq!(Kilometers::from(Meters::from(km)), km);

    let h = Hours::new(1.75);
    assert_eq!(Hours::from(Seconds::from(h)), h);
}

#[test]
fn conversions_combine_with_velocity() {
    // 72 km/h is exactly 20 m/s.
    let v = Meters::from(Kilometers::new(72.0)) / Seconds::from(Hours::new(1.0));
    assert_eq!(v, MetersPerSecond::new(20.0));
}

#[test]
fn default_is_zero() {
    assert_eq!(Meters::default(), Meters::new(0.0));
    assert_eq!(Hours::default().value(), 0.0);
}
