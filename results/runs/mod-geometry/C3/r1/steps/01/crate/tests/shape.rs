//! Tests for the `Shape` implementations.

#![expect(
    clippy::float_cmp,
    reason = "inputs are chosen so expected results are exactly representable"
)]

use std::f64::consts::PI;

use geom::{Circle, Point, Polygon, Rect, Shape, Vector};

const EPS: f64 = 1e-9;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < EPS
}

fn pts(coords: &[(f64, f64)]) -> Vec<Point> {
    coords.iter().map(|&(x, y)| Point::new(x, y)).collect()
}

// --- Rect -------------------------------------------------------------------

#[test]
fn rect_area_and_perimeter() {
    let r = Rect::new(Point::new(-1.0, 2.0), Point::new(3.0, 5.0));
    assert_eq!(r.width(), 4.0);
    assert_eq!(r.height(), 3.0);
    assert_eq!(r.area(), 12.0);
    assert_eq!(r.perimeter(), 14.0);
}

#[test]
fn rect_matches_polygon_with_same_corners() {
    let r = Rect::new(Point::new(1.0, 1.0), Point::new(4.5, 3.0));
    let p = Polygon::new(pts(&[(1.0, 1.0), (4.5, 1.0), (4.5, 3.0), (1.0, 3.0)]));
    assert!(close(r.area(), p.area()));
    assert!(close(r.perimeter(), p.perimeter()));
}

#[test]
fn degenerate_rect_has_zero_area() {
    let p = Point::new(2.0, 2.0);
    let r = Rect::new(p, Point::new(5.0, 2.0));
    assert_eq!(r.area(), 0.0);
    assert_eq!(r.perimeter(), 6.0);
    assert_eq!(Rect::new(p, p).area(), 0.0);
}

#[test]
fn rect_rejects_inverted_corners() {
    let lo = Point::new(0.0, 0.0);
    for hi in [
        Point::new(-1.0, 1.0),
        Point::new(1.0, -1.0),
        Point::new(f64::NAN, 1.0),
    ] {
        let err = Rect::try_new(lo, hi).unwrap_err();
        assert!(err.is_inverted_corners());
        assert!(!err.is_too_few_vertices());
    }
}

#[test]
#[should_panic(expected = "invalid Rect")]
fn rect_new_panics_on_inverted_corners() {
    let _ = Rect::new(Point::new(1.0, 1.0), Point::new(0.0, 0.0));
}

// --- Circle -----------------------------------------------------------------

#[test]
fn unit_circle_area_and_perimeter() {
    let c = Circle::new(Point::new(10.0, -3.0), 1.0);
    assert!(close(c.area(), PI));
    assert!(close(c.perimeter(), 2.0 * PI));
}

#[test]
fn circle_area_grows_quadratically_and_perimeter_linearly() {
    let center = Point::new(0.0, 0.0);
    let small = Circle::new(center, 1.5);
    let big = Circle::new(center, 4.5);
    assert!(close(big.area(), 9.0 * small.area()));
    assert!(close(big.perimeter(), 3.0 * small.perimeter()));
    // A = P * r / 2 for any circle.
    assert!(close(big.area(), big.perimeter() * big.radius() / 2.0));
}

#[test]
fn circle_rejects_invalid_radius() {
    let center = Point::new(0.0, 0.0);
    for radius in [-1.0, f64::NAN, f64::INFINITY] {
        let err = Circle::try_new(center, radius).unwrap_err();
        assert!(err.is_invalid_radius(), "radius {radius}");
    }
    assert_eq!(Circle::new(center, 0.0).area(), 0.0);
}

#[test]
#[should_panic(expected = "invalid Circle")]
fn circle_new_panics_on_negative_radius() {
    let _ = Circle::new(Point::new(0.0, 0.0), -0.5);
}

// --- Polygon ----------------------------------------------------------------

#[test]
fn right_triangle_area_and_perimeter() {
    let t = Polygon::new(pts(&[(0.0, 0.0), (4.0, 0.0), (0.0, 3.0)]));
    assert_eq!(t.area(), 6.0);
    assert_eq!(t.perimeter(), 12.0);
}

#[test]
fn polygon_area_is_independent_of_winding_and_start_vertex() {
    let ccw = pts(&[(0.0, 0.0), (5.0, 1.0), (6.0, 4.0), (2.0, 6.0), (-1.0, 3.0)]);
    let expected = Polygon::new(ccw.clone());

    let mut cw = ccw.clone();
    cw.reverse();
    let mut rotated = ccw;
    rotated.rotate_left(2);

    for p in [Polygon::new(cw), Polygon::new(rotated)] {
        assert!(close(p.area(), expected.area()));
        assert!(close(p.perimeter(), expected.perimeter()));
    }
}

#[test]
fn polygon_measures_are_translation_invariant() {
    let base = pts(&[(0.0, 0.0), (3.0, 0.0), (3.0, 2.0), (1.0, 4.0)]);
    let offset = Vector::new(-100.0, 250.0);
    let moved: Vec<Point> = base.iter().map(|&p| p + offset).collect();
    let (a, b) = (Polygon::new(base), Polygon::new(moved));
    assert!(close(a.area(), b.area()));
    assert!(close(a.perimeter(), b.perimeter()));
}

#[test]
fn concave_polygon_area() {
    // L shape: a 2x2 square with the top-right 1x1 quadrant removed.
    let l = Polygon::new(pts(&[
        (0.0, 0.0),
        (2.0, 0.0),
        (2.0, 1.0),
        (1.0, 1.0),
        (1.0, 2.0),
        (0.0, 2.0),
    ]));
    assert_eq!(l.area(), 3.0);
    assert_eq!(l.perimeter(), 8.0);
}

#[test]
fn polygon_keeps_vertices_in_order() {
    let points = pts(&[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)]);
    assert_eq!(Polygon::new(points.clone()).points(), points.as_slice());
}

#[test]
fn polygon_rejects_fewer_than_three_vertices() {
    for n in 0..3 {
        let points = pts(&[(0.0, 0.0), (1.0, 0.0)])
            .into_iter()
            .cycle()
            .take(n)
            .collect();
        let err = Polygon::try_new(points).unwrap_err();
        assert!(err.is_too_few_vertices());
        assert!(
            err.to_string()
                .starts_with(&format!("polygon needs at least 3 vertices, got {n}"))
        );
    }
}

#[test]
#[should_panic(expected = "invalid Polygon")]
fn polygon_new_panics_on_two_vertices() {
    let _ = Polygon::new(pts(&[(0.0, 0.0), (1.0, 1.0)]));
}

// --- Trait objects ----------------------------------------------------------

#[test]
fn shapes_work_as_trait_objects() {
    let shapes: Vec<Box<dyn Shape>> = vec![
        Box::new(Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 2.0))),
        Box::new(Circle::new(Point::new(0.0, 0.0), 1.0)),
        Box::new(Polygon::new(pts(&[(0.0, 0.0), (4.0, 0.0), (0.0, 3.0)]))),
    ];
    let total: f64 = shapes.iter().map(|s| s.area()).sum();
    assert!(close(total, 4.0 + PI + 6.0));
}
