//! Exercises the public API exactly as a downstream crate would see it,
//! importing everything from the crate root.

use std::f64::consts::PI;

use geom::{Circle, Point, Polygon, Rect, Shape, Vector};

fn approx_eq(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
}

#[test]
fn types_are_reachable_by_full_path() {
    let p = geom::Point::new(1.0, 2.0);
    let v = geom::Vector::new(3.0, 4.0);
    let _: &dyn geom::Shape = &geom::Rect::new(p, p + v);
    let _: &dyn geom::Shape = &geom::Circle::new(p, 1.0);
    let _: &dyn geom::Shape =
        &geom::Polygon::new(vec![p, p + v, p + v * 2.0 - Vector::new(0.0, 1.0)]);
}

#[test]
fn point_vector_arithmetic() {
    let a = Point::new(1.0, 2.0);
    let b = Point::new(4.0, 6.0);
    let d: Vector = b - a;
    assert_eq!(d, Vector::new(3.0, 4.0));
    assert_eq!(a + d, b);
    assert_eq!(b - d, a);
    assert_eq!(d + d, d * 2.0);
    assert_eq!(d - d, Vector::default());
    assert_eq!(-d, Vector::new(-3.0, -4.0));
    assert!(approx_eq(d.length(), 5.0));
    assert!(approx_eq(d.dot(Vector::new(1.0, 1.0)), 7.0));
    assert!(approx_eq(a.x(), 1.0) && approx_eq(a.y(), 2.0));
    assert!(approx_eq(d.x(), 3.0) && approx_eq(d.y(), 4.0));
}

#[test]
fn shapes_as_trait_objects() {
    let shapes: Vec<Box<dyn Shape>> = vec![
        Box::new(Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 3.0))),
        Box::new(Circle::new(Point::new(0.0, 0.0), 1.0)),
        Box::new(Polygon::new(vec![
            Point::new(0.0, 0.0),
            Point::new(4.0, 0.0),
            Point::new(0.0, 3.0),
        ])),
    ];
    let area: f64 = shapes.iter().map(|s| s.area()).sum();
    let perimeter: f64 = shapes.iter().map(|s| s.perimeter()).sum();
    assert!(approx_eq(area, 6.0 + PI + 6.0));
    assert!(approx_eq(perimeter, 10.0 + 2.0 * PI + 12.0));
}

#[test]
fn rect_and_equivalent_polygon_agree() {
    let rect = Rect::new(Point::new(-1.0, -2.0), Point::new(3.0, 5.0));
    let poly = Polygon::new(vec![
        rect.min(),
        Point::new(rect.max().x(), rect.min().y()),
        rect.max(),
        Point::new(rect.min().x(), rect.max().y()),
    ]);
    assert!(approx_eq(rect.area(), poly.area()));
    assert!(approx_eq(rect.perimeter(), poly.perimeter()));
}

#[test]
fn generic_over_shape() {
    fn describe<S: Shape>(s: &S) -> (f64, f64) {
        (s.area(), s.perimeter())
    }
    let (a, p) = describe(&Circle::new(Point::new(0.0, 0.0), 2.0));
    assert!(approx_eq(a, 4.0 * PI));
    assert!(approx_eq(p, 4.0 * PI));
}
