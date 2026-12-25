use units::{Hours, Kilograms, Kilometers, Meters, MetersPerSecond, Newtons, Seconds};

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn same_unit_arithmetic_and_comparison() {
    let a = Meters::new(3.0);
    let b = Meters::new(1.5);
    assert!(close((a + b).value(), 4.5));
    assert!(close((a - b).value(), 1.5));
    assert!(close((a * 2.0).value(), 6.0));
    assert!(close((a / 2.0).value(), 1.5));
    assert!(a > b && b < a);
    assert!(Kilograms::new(2.0) == Kilograms::new(2.0));
    assert!(close((Newtons::new(1.0) + Newtons::new(2.0)).value(), 3.0));
}

#[test]
fn derived_units() {
    let speed: MetersPerSecond = Meters::new(100.0) / Seconds::new(20.0);
    assert!(close(speed.value(), 5.0));
    let distance: Meters = speed * Seconds::new(3.0);
    assert!(close(distance.value(), 15.0));
}

#[test]
fn conversions() {
    let m: Meters = Kilometers::new(1.5).into();
    assert!(close(m.value(), 1_500.0));
    let km = Kilometers::from(Meters::new(250.0));
    assert!(close(km.value(), 0.25));
    let s: Seconds = Hours::new(2.0).into();
    assert!(close(s.value(), 7_200.0));
    let h = Hours::from(Seconds::new(1_800.0));
    assert!(close(h.value(), 0.5));
}

#[test]
fn display() {
    assert_eq!(Meters::new(3.5).to_string(), "3.5 m");
    // Only `3.5 m` is specified exactly; whole numbers may print as `2` or `2.0`.
    for (text, number, symbol) in [
        (Kilometers::new(2.0).to_string(), 2.0, "km"),
        (MetersPerSecond::new(1.25).to_string(), 1.25, "m/s"),
        (Newtons::new(9.0).to_string(), 9.0, "N"),
        (Hours::new(1.0).to_string(), 1.0, "h"),
    ] {
        let (n, s) = text.split_once(' ').expect("number, space, symbol");
        assert!(close(n.parse::<f64>().expect("number"), number) && s == symbol, "{text:?}");
    }
}
