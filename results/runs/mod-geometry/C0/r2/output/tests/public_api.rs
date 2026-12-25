//! Exercises the crate through its public paths, as a downstream user would.

use geom::{Circle, Point, Polygon, Rect, Shape, Vector};

#[test]
fn types_reachable_from_crate_root_and_modules() {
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
    assert_eq!(Vector::new(1.0, 1.0) * 2.0, Vector::new(2.0, 2.0));
}

#[test]
fn shapes_as_trait_objects() {
    let shapes: Vec<Box<dyn Shape>> = vec![
        Box::new(Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 2.0))),
        Box::new(Circle::new(Point::new(0.0, 0.0), 1.0)),
        Box::new(Polygon::new(vec![
            Point::new(0.0, 0.0),
            Point::new(2.0, 0.0),
            Point::new(2.0, 2.0),
            Point::new(0.0, 2.0),
        ])),
    ];
    let total: f64 = shapes.iter().map(|s| s.area()).sum();
    assert!((total - (8.0 + std::f64::consts::PI)).abs() < 1e-12);
}

#[test]
fn polygon_from_rect_corners_matches_rect() {
    let (min, max) = (Point::new(-1.0, -2.0), Point::new(3.0, 1.0));
    let rect = Rect::new(min, max);
    let poly = Polygon::new(vec![
        min,
        Point::new(max.x(), min.y()),
        max,
        Point::new(min.x(), max.y()),
    ]);
    assert!((rect.area() - poly.area()).abs() < 1e-12);
    assert!((rect.perimeter() - poly.perimeter()).abs() < 1e-12);
}

#[test]
fn point_vector_round_trip() {
    let a = Point::new(1.0, 2.0);
    let b = Point::new(4.0, 6.0);
    let d = b - a;
    assert_eq!(d.length(), 5.0);
    assert_eq!(a + d, b);
    assert_eq!(b - d, a);
    assert_eq!(a + (d + -d), a);
    assert_eq!(d - d, Vector::default());
}
