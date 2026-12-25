//! Tests that exercise the crate through its public import paths.

use std::f64::consts::PI;

#[test]
fn types_are_reachable_from_crate_root() {
    let a = geom::Point::new(0.0, 0.0);
    let b = geom::Point::new(3.0, 4.0);
    let v: geom::Vector = b - a;
    assert_eq!(v.length(), 5.0);

    let rect = geom::Rect::new(a, b);
    let circle = geom::Circle::new(a, 1.0);
    let polygon = geom::Polygon::new(vec![a, geom::Point::new(3.0, 0.0), b]);
    let shapes: [&dyn geom::Shape; 3] = [&rect, &circle, &polygon];
    let areas: Vec<f64> = shapes.iter().map(|s| s.area()).collect();
    assert_eq!(areas, [12.0, PI, 6.0]);
}

#[test]
fn types_are_reachable_from_their_modules() {
    use geom::primitives::{Point, Vector};
    use geom::shapes::{Circle, Polygon, Rect, Shape};

    let p = Point::new(1.0, 1.0) + Vector::new(1.0, 1.0);
    assert_eq!(p, Point::new(2.0, 2.0));
    assert_eq!(Rect::new(Point::new(0.0, 0.0), p).perimeter(), 8.0);
    assert_eq!(Circle::new(p, 0.0).area(), 0.0);
    let triangle = Polygon::new(vec![Point::new(0.0, 0.0), Point::new(2.0, 0.0), p]);
    assert_eq!(triangle.area(), 2.0);
}

#[test]
fn module_and_root_paths_name_the_same_types() {
    let p: geom::Point = geom::primitives::Point::new(1.0, 2.0);
    let v: geom::Vector = geom::primitives::Vector::new(1.0, 2.0);
    let r: geom::Rect = geom::shapes::Rect::new(p, p + v);
    assert_eq!(geom::shapes::Shape::area(&r), 2.0);
}

#[test]
fn prelude_brings_everything_into_scope() {
    use geom::prelude::*;

    let center = Point::new(0.0, 0.0);
    let offset = -(Vector::new(1.0, 0.0) * 2.0);
    let circle = Circle::new(center - offset, 2.0);
    assert_eq!(circle.center(), Point::new(2.0, 0.0));
    assert_eq!(circle.perimeter(), 4.0 * PI);
}
