//! Checks that the public types are reachable through every documented path.

use std::f64::consts::PI;

#[test]
fn types_are_reachable_from_crate_root() {
    let a = geom::Point::new(0.0, 0.0);
    let b = geom::Point::new(3.0, 4.0);
    let v: geom::Vector = b - a;
    assert_eq!(v.length(), 5.0);

    let shapes: Vec<Box<dyn geom::Shape>> = vec![
        Box::new(geom::Rect::new(a, b)),
        Box::new(geom::Circle::new(a, 1.0)),
        Box::new(geom::Polygon::new(vec![a, geom::Point::new(3.0, 0.0), b])),
    ];
    let areas: Vec<f64> = shapes.iter().map(|s| s.area()).collect();
    assert_eq!(areas, vec![12.0, PI, 6.0]);
}

#[test]
fn types_are_reachable_from_modules() {
    use geom::primitive::{Point, Vector};
    use geom::shape::{Circle, Polygon, Rect, Shape};

    let origin = Point::new(0.0, 0.0);
    assert_eq!(origin + Vector::new(1.0, 1.0), Point::new(1.0, 1.0));
    assert_eq!(Rect::new(origin, Point::new(1.0, 1.0)).perimeter(), 4.0);
    assert_eq!(Circle::new(origin, 1.0).perimeter(), 2.0 * PI);
    let triangle = Polygon::new(vec![origin, Point::new(1.0, 0.0), Point::new(0.0, 1.0)]);
    assert_eq!(triangle.area(), 0.5);
}

#[test]
fn prelude_brings_everything_into_scope() {
    use geom::prelude::*;

    let v = Vector::new(1.0, 2.0);
    assert_eq!(-v * 2.0, Vector::new(-2.0, -4.0));
    let circle = Circle::new(Point::new(0.0, 0.0), 2.0);
    // `area` resolves only if the `Shape` trait is in scope.
    assert_eq!(circle.area(), 4.0 * PI);
    let _ = (Rect::new, Polygon::new);
}
