//! Exercises the public API the way a downstream crate would.

use geom::{Circle, Point, Polygon, Rect, Shape, Vector};

#[test]
fn types_are_reachable_from_crate_root_and_modules() {
    let _: geom::Point = geom::primitives::Point::new(0.0, 0.0);
    let _: geom::Vector = geom::primitives::Vector::new(0.0, 0.0);
    let _: geom::Rect = geom::shapes::Rect::new(Point::new(0.0, 0.0), Point::new(1.0, 1.0));
    let _: geom::Circle = geom::shapes::Circle::new(Point::new(0.0, 0.0), 1.0);
}

#[test]
fn prelude_brings_everything_into_scope() {
    use geom::prelude::*;
    let r = Rect::new(Point::new(0.0, 0.0), Point::new(1.0, 2.0));
    assert_eq!(r.area(), 2.0);
    assert_eq!(Vector::new(3.0, 4.0).length(), 5.0);
}

#[test]
fn shapes_as_trait_objects() {
    let shapes: Vec<Box<dyn Shape>> = vec![
        Box::new(Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 3.0))),
        Box::new(Circle::new(Point::new(0.0, 0.0), 1.0)),
        Box::new(Polygon::new(vec![
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(0.0, 1.0),
        ])),
    ];
    let total: f64 = shapes.iter().map(|s| s.area()).sum();
    assert!((total - (6.0 + std::f64::consts::PI + 0.5)).abs() < 1e-12);
}

#[test]
fn rect_matches_equivalent_polygon() {
    let (min, max) = (Point::new(-1.0, 2.0), Point::new(3.0, 5.0));
    let rect = Rect::new(min, max);
    let poly = Polygon::new(vec![
        min,
        Point::new(max.x(), min.y()),
        max,
        Point::new(min.x(), max.y()),
    ]);
    assert_eq!(rect.area(), poly.area());
    assert_eq!(rect.perimeter(), poly.perimeter());
}

#[test]
fn vector_arithmetic_composes() {
    let a = Point::new(1.0, 1.0);
    let b = Point::new(4.0, 5.0);
    let d = b - a;
    assert_eq!(a + d * 0.5 - d * 0.5, a);
    assert_eq!(d + (-d), Vector::default());
    assert_eq!((d - d).length(), 0.0);
}
