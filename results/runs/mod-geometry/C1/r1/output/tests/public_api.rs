//! Checks that the public API is reachable through each supported path.

use geom::{Circle, Point, Polygon, Rect, Shape, Vector};

#[test]
fn types_are_reachable_from_crate_root() {
    let shapes: Vec<Box<dyn Shape>> = vec![
        Box::new(Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 3.0))),
        Box::new(Circle::new(Point::new(0.0, 0.0), 1.0)),
        Box::new(Polygon::new(vec![
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(0.0, 1.0),
        ])),
    ];
    let total_area: f64 = shapes.iter().map(|s| s.area()).sum();
    assert!((total_area - (6.0 + std::f64::consts::PI + 0.5)).abs() < 1e-12);
}

#[test]
fn module_paths_name_the_same_types_as_root() {
    let p: geom::primitives::Point = Point::new(1.0, 2.0);
    let v: geom::primitives::Vector = Vector::new(3.0, 4.0);
    let r: geom::shapes::Rect = Rect::new(p, p + v);
    assert_eq!(geom::shapes::Shape::area(&r), 12.0);
}

#[test]
fn prelude_exports_everything() {
    use geom::prelude::*;

    let c = Circle::new(Point::new(0.0, 0.0), 1.0);
    let v = Vector::new(1.0, 0.0);
    assert_eq!(c.center() + v * c.radius(), Point::new(1.0, 0.0));
    let _ = Polygon::new(vec![Point::default(); 3]);
    let _ = Rect::new(Point::default(), Point::default());
}
