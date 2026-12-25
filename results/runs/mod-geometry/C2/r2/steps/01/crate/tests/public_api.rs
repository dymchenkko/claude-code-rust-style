//! Exercises the crate through its public, root-level API.

#![expect(
    clippy::float_cmp,
    reason = "expected values are exactly representable"
)]

use geom::{Circle, Point, Polygon, Rect, Shape, Vector};

/// Compile-time check that every type is reachable from the crate root.
fn takes_shape(_: &dyn geom::Shape) {}

#[test]
fn root_paths_resolve() {
    let origin = geom::Point::new(0.0, 0.0);
    let offset = geom::Vector::new(1.0, 1.0);
    takes_shape(&geom::Rect::new(origin, origin + offset));
    takes_shape(&geom::Circle::new(origin, 1.0));
    takes_shape(&geom::Polygon::new(vec![
        origin,
        geom::Point::new(1.0, 0.0),
        geom::Point::new(0.0, 1.0),
    ]));
}

#[test]
fn point_vector_round_trip() {
    let a = Point::new(1.0, 2.0);
    let b = Point::new(-3.0, 5.0);
    let v = b - a;
    assert_eq!(a + v, b);
    assert_eq!(b - v, a);
    assert_eq!(v + (-v), Vector::default());
    assert_eq!(v - v * 2.0, -v);
    assert_eq!(v.dot(v), v.length() * v.length());
}

#[test]
fn shapes_as_trait_objects() {
    let shapes: Vec<Box<dyn Shape>> = vec![
        Box::new(Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 3.0))),
        Box::new(Circle::new(Point::new(0.0, 0.0), 1.0)),
        Box::new(Polygon::new(vec![
            Point::new(0.0, 0.0),
            Point::new(3.0, 0.0),
            Point::new(0.0, 4.0),
        ])),
    ];
    let areas: Vec<f64> = shapes.iter().map(|s| s.area()).collect();
    let perimeters: Vec<f64> = shapes.iter().map(|s| s.perimeter()).collect();
    assert_eq!(areas[0], 6.0);
    assert!((areas[1] - std::f64::consts::PI).abs() < 1e-12);
    assert_eq!(areas[2], 6.0);
    assert_eq!(perimeters[0], 10.0);
    assert!((perimeters[1] - 2.0 * std::f64::consts::PI).abs() < 1e-12);
    assert_eq!(perimeters[2], 12.0);
}

#[test]
fn rect_and_equivalent_polygon_agree() {
    let rect = Rect::new(Point::new(1.0, 2.0), Point::new(4.0, 7.0));
    let polygon = Polygon::new(vec![
        rect.min(),
        Point::new(rect.max().x(), rect.min().y()),
        rect.max(),
        Point::new(rect.min().x(), rect.max().y()),
    ]);
    assert_eq!(rect.area(), polygon.area());
    assert_eq!(rect.perimeter(), polygon.perimeter());
}
