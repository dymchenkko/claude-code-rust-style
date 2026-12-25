//! Behavior of `Rect`, `Circle`, `Polygon` and the `Shape` trait.

#![expect(
    clippy::float_cmp,
    reason = "compared values are exactly representable in f64"
)]

use std::f64::consts::PI;

use geom::{Circle, Point, Polygon, Rect, Shape, Vector};

const EPS: f64 = 1e-9;

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < EPS,
        "expected {expected}, got {actual}"
    );
}

fn pts(coords: &[(f64, f64)]) -> Vec<Point> {
    coords.iter().map(|&(x, y)| Point::new(x, y)).collect()
}

#[test]
fn rect_area_and_perimeter() {
    let r = Rect::new(Point::new(-1.0, 2.0), Point::new(3.0, 5.0));
    assert_eq!(r.width(), 4.0);
    assert_eq!(r.height(), 3.0);
    assert_eq!(r.area(), 12.0);
    assert_eq!(r.perimeter(), 14.0);
}

#[test]
fn degenerate_rect_has_zero_area() {
    let r = Rect::new(Point::new(0.0, 1.0), Point::new(5.0, 1.0));
    assert_eq!(r.area(), 0.0);
    assert_eq!(r.perimeter(), 10.0);
}

#[test]
fn rect_rejects_inverted_corners() {
    let err = Rect::try_new(Point::new(0.0, 2.0), Point::new(1.0, 1.0)).unwrap_err();
    assert!(err.is_inverted_rect());
    assert!(!err.is_invalid_radius());
    assert!(err.to_string().contains("(0, 2)"));
}

#[test]
fn rect_rejects_nan() {
    let err = Rect::try_new(Point::new(f64::NAN, 0.0), Point::new(1.0, 1.0)).unwrap_err();
    assert!(err.is_inverted_rect());
}

#[test]
#[should_panic(expected = "must not exceed max")]
fn rect_new_panics_on_inverted_corners() {
    let _ = Rect::new(Point::new(2.0, 0.0), Point::new(1.0, 1.0));
}

#[test]
fn circle_area_and_perimeter() {
    let c = Circle::new(Point::new(5.0, 5.0), 3.0);
    assert_close(c.area(), 9.0 * PI);
    assert_close(c.perimeter(), 6.0 * PI);
}

#[test]
fn circle_area_grows_quadratically() {
    let center = Point::default();
    let small = Circle::new(center, 1.5);
    let big = Circle::new(center, 3.0);
    assert_close(big.area(), 4.0 * small.area());
    assert_close(big.perimeter(), 2.0 * small.perimeter());
}

#[test]
fn zero_radius_circle_is_allowed() {
    let c = Circle::new(Point::default(), 0.0);
    assert_eq!(c.area(), 0.0);
}

#[test]
fn circle_rejects_negative_and_nan_radius() {
    for radius in [-1.0, f64::NAN] {
        let err = Circle::try_new(Point::default(), radius).unwrap_err();
        assert!(err.is_invalid_radius());
    }
}

#[test]
#[should_panic(expected = "non-negative")]
fn circle_new_panics_on_negative_radius() {
    let _ = Circle::new(Point::default(), -0.5);
}

#[test]
fn polygon_square_matches_rect() {
    let square = Polygon::new(pts(&[(1.0, 1.0), (4.0, 1.0), (4.0, 4.0), (1.0, 4.0)]));
    let rect = Rect::new(Point::new(1.0, 1.0), Point::new(4.0, 4.0));
    assert_close(square.area(), rect.area());
    assert_close(square.perimeter(), rect.perimeter());
}

#[test]
fn polygon_area_ignores_orientation() {
    let ccw = pts(&[(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (1.0, 5.0)]);
    let cw: Vec<Point> = ccw.iter().rev().copied().collect();
    let a = Polygon::new(ccw).area();
    let b = Polygon::new(cw).area();
    assert!(a > 0.0);
    assert_close(a, b);
}

#[test]
fn polygon_is_invariant_under_translation() {
    let coords = [
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 2.0),
        (2.0, 2.0),
        (2.0, 5.0),
        (0.0, 5.0),
    ];
    let shift = Vector::new(-100.0, 250.0);
    let original = Polygon::new(pts(&coords));
    let moved = Polygon::new(pts(&coords).into_iter().map(|p| p + shift).collect());
    assert_close(original.area(), moved.area());
    assert_close(original.perimeter(), moved.perimeter());
}

#[test]
fn concave_polygon_area() {
    // L-shape: a 6x2 bar plus a 2x3 column = 12 + 6.
    let l = Polygon::new(pts(&[
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 2.0),
        (2.0, 2.0),
        (2.0, 5.0),
        (0.0, 5.0),
    ]));
    assert_close(l.area(), 18.0);
    assert_close(l.perimeter(), 22.0);
}

#[test]
fn right_triangle_perimeter_includes_closing_edge() {
    let t = Polygon::new(pts(&[(0.0, 0.0), (3.0, 0.0), (0.0, 4.0)]));
    assert_close(t.area(), 6.0);
    assert_close(t.perimeter(), 3.0 + 4.0 + 5.0);
}

#[test]
fn regular_polygon_approaches_circle() {
    let n = 1000;
    let vertices = (0..n)
        .map(|i| {
            let angle = 2.0 * PI * f64::from(i) / f64::from(n);
            Point::new(angle.cos(), angle.sin())
        })
        .collect();
    let polygon = Polygon::new(vertices);
    let circle = Circle::new(Point::default(), 1.0);
    assert!(polygon.area() < circle.area());
    assert!((polygon.area() - circle.area()).abs() < 1e-4);
    assert!((polygon.perimeter() - circle.perimeter()).abs() < 1e-4);
}

#[test]
fn polygon_keeps_vertex_order() {
    let points = pts(&[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)]);
    assert_eq!(Polygon::new(points.clone()).vertices(), points.as_slice());
}

#[test]
fn polygon_rejects_too_few_vertices() {
    for count in 0..3 {
        let points = vec![Point::default(); count];
        let err = Polygon::try_new(points).unwrap_err();
        assert!(err.is_too_few_vertices());
    }
}

#[test]
#[should_panic(expected = "at least 3 vertices, got 2")]
fn polygon_new_panics_on_too_few_vertices() {
    let _ = Polygon::new(pts(&[(0.0, 0.0), (1.0, 1.0)]));
}

#[test]
fn shape_trait_works_with_mixed_shapes() {
    let shapes: Vec<Box<dyn Shape>> = vec![
        Box::new(Rect::new(Point::default(), Point::new(2.0, 2.0))),
        Box::new(Circle::new(Point::default(), 1.0)),
        Box::new(Polygon::new(pts(&[(0.0, 0.0), (2.0, 0.0), (0.0, 2.0)]))),
    ];
    let total: f64 = shapes.iter().map(|s| s.area()).sum();
    assert_close(total, 4.0 + PI + 2.0);
}
