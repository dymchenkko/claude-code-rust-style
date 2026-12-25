//! Exercises the public API the way a downstream user would.

use geom::{Circle, Point, Polygon, Rect, Shape, Vector};

#[test]
fn root_and_module_paths_name_the_same_types() {
    let p: geom::primitives::Point = geom::Point::new(1.0, 2.0);
    let _: geom::Vector = geom::primitives::Vector::new(0.0, 0.0);
    let _: &dyn geom::shapes::Shape = &geom::Rect::new(p, p);
    let _: geom::shapes::Circle = Circle::new(p, 1.0);
    let _: geom::shapes::Polygon = Polygon::new(vec![p, p, p]);
}

#[test]
fn prelude_brings_everything_into_scope() {
    use geom::prelude::*;
    let r = Rect::new(Point::new(0.0, 0.0), Point::new(1.0, 1.0));
    let _ = Vector::new(1.0, 1.0);
    let _ = Circle::new(Point::new(0.0, 0.0), 1.0);
    let _ = Polygon::new(vec![Point::new(0.0, 0.0); 3]);
    assert_eq!(r.area(), 1.0);
}

#[test]
fn point_vector_arithmetic() {
    let a = Point::new(1.0, 1.0);
    let b = Point::new(4.0, 5.0);
    let d = b - a;
    assert_eq!(d, Vector::new(3.0, 4.0));
    assert_eq!(d.length(), 5.0);
    assert_eq!(a + d, b);
    assert_eq!(b - d, a);
    assert_eq!(a + (d * 0.5 + -d * 0.5), a);
    assert_eq!((d - d).dot(d), 0.0);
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
    let areas: Vec<f64> = shapes.iter().map(|s| s.area()).collect();
    assert_eq!(areas[0], 4.0);
    assert!((areas[1] - std::f64::consts::PI).abs() < 1e-12);
    assert_eq!(areas[2], areas[0]);
    assert_eq!(shapes[2].perimeter(), shapes[0].perimeter());
}
