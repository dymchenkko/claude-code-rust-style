//! Shape construction, area and perimeter.

#![expect(
    clippy::float_cmp,
    reason = "inputs are chosen so results are exactly representable"
)]

use std::f64::consts::PI;

use geom::{Circle, Point, Polygon, Rect, Shape};

const EPS: f64 = 1e-9;

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= EPS * expected.abs().max(1.0),
        "expected {expected}, got {actual}"
    );
}

fn pts(coords: &[(f64, f64)]) -> Vec<Point> {
    coords.iter().map(|&(x, y)| Point::new(x, y)).collect()
}

// --- Rect ---

#[test]
fn rect_area_and_perimeter() {
    let r = Rect::new(Point::new(-1.0, 2.0), Point::new(3.0, 5.0));
    assert_eq!(r.width(), 4.0);
    assert_eq!(r.height(), 3.0);
    assert_eq!(r.area(), 12.0);
    assert_eq!(r.perimeter(), 14.0);
    assert_eq!(r.min(), Point::new(-1.0, 2.0));
    assert_eq!(r.max(), Point::new(3.0, 5.0));
}

#[test]
fn rect_is_translation_invariant() {
    let a = Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 7.0));
    let b = Rect::new(Point::new(100.0, -50.0), Point::new(102.0, -43.0));
    assert_eq!(a.area(), b.area());
    assert_eq!(a.perimeter(), b.perimeter());
}

#[test]
fn degenerate_rect_has_zero_area() {
    let p = Point::new(1.0, 1.0);
    let line = Rect::new(p, Point::new(5.0, 1.0));
    assert_eq!(line.area(), 0.0);
    assert_eq!(line.perimeter(), 8.0);
    assert_eq!(Rect::new(p, p).perimeter(), 0.0);
}

#[test]
fn rect_rejects_inverted_or_nan_corners() {
    let lo = Point::new(0.0, 0.0);
    let hi = Point::new(1.0, 1.0);
    assert!(Rect::try_new(hi, lo).unwrap_err().is_inverted_bounds());
    assert!(
        Rect::try_new(Point::new(2.0, 0.0), hi)
            .unwrap_err()
            .is_inverted_bounds()
    );
    assert!(
        Rect::try_new(Point::new(0.0, 2.0), hi)
            .unwrap_err()
            .is_inverted_bounds()
    );
    assert!(
        Rect::try_new(Point::new(f64::NAN, 0.0), hi)
            .unwrap_err()
            .is_inverted_bounds()
    );
}

#[test]
#[should_panic(expected = "invalid rectangle")]
fn rect_new_panics_on_inverted_corners() {
    let _ = Rect::new(Point::new(1.0, 1.0), Point::new(0.0, 0.0));
}

// --- Circle ---

#[test]
fn circle_area_and_perimeter() {
    let c = Circle::new(Point::new(3.0, -1.0), 1.5);
    assert_close(c.area(), PI * 2.25);
    assert_close(c.perimeter(), 3.0 * PI);
    assert_eq!(c.center(), Point::new(3.0, -1.0));
    assert_eq!(c.radius(), 1.5);
}

#[test]
fn circle_area_scales_quadratically_and_perimeter_linearly() {
    let center = Point::default();
    let small = Circle::new(center, 1.0);
    let big = Circle::new(center, 3.0);
    assert_close(big.area(), 9.0 * small.area());
    assert_close(big.perimeter(), 3.0 * small.perimeter());
}

#[test]
fn zero_radius_circle_is_allowed() {
    let c = Circle::new(Point::default(), 0.0);
    assert_eq!(c.area(), 0.0);
    assert_eq!(c.perimeter(), 0.0);
}

#[test]
fn circle_rejects_bad_radius() {
    let center = Point::default();
    for radius in [-1.0, f64::NAN, f64::INFINITY] {
        let err = Circle::try_new(center, radius).unwrap_err();
        assert!(err.is_invalid_radius(), "radius {radius}");
    }
}

#[test]
#[should_panic(expected = "invalid circle")]
fn circle_new_panics_on_negative_radius() {
    let _ = Circle::new(Point::default(), -0.5);
}

// --- Polygon ---

#[test]
fn right_triangle() {
    let t = Polygon::new(pts(&[(0.0, 0.0), (3.0, 0.0), (0.0, 4.0)]));
    assert_close(t.area(), 6.0);
    assert_close(t.perimeter(), 12.0);
}

#[test]
fn polygon_area_is_independent_of_orientation_and_start_vertex() {
    let ccw = pts(&[(0.0, 0.0), (4.0, 0.0), (5.0, 3.0), (1.0, 4.0)]);
    let mut cw = ccw.clone();
    cw.reverse();
    let mut rotated = ccw.clone();
    rotated.rotate_left(2);

    let reference = Polygon::new(ccw);
    for other in [Polygon::new(cw), Polygon::new(rotated)] {
        assert_close(other.area(), reference.area());
        assert_close(other.perimeter(), reference.perimeter());
    }
}

#[test]
fn rectangular_polygon_matches_rect() {
    let rect = Rect::new(Point::new(1.0, 2.0), Point::new(6.0, 5.0));
    let poly = Polygon::new(pts(&[(1.0, 2.0), (6.0, 2.0), (6.0, 5.0), (1.0, 5.0)]));
    assert_close(poly.area(), rect.area());
    assert_close(poly.perimeter(), rect.perimeter());
}

#[test]
fn concave_polygon_area() {
    // An L shape: a 2x2 square with the top-right 1x1 quadrant removed.
    let l = Polygon::new(pts(&[
        (0.0, 0.0),
        (2.0, 0.0),
        (2.0, 1.0),
        (1.0, 1.0),
        (1.0, 2.0),
        (0.0, 2.0),
    ]));
    assert_close(l.area(), 3.0);
    assert_close(l.perimeter(), 8.0);
}

#[test]
fn regular_polygon_approaches_circle() {
    let n = 10_000_u32;
    let points = (0..n)
        .map(|i| {
            let theta = 2.0 * PI * f64::from(i) / f64::from(n);
            Point::new(theta.cos(), theta.sin())
        })
        .collect();
    let poly = Polygon::new(points);
    let circle = Circle::new(Point::default(), 1.0);
    assert!((poly.area() - circle.area()).abs() < 1e-6);
    assert!((poly.perimeter() - circle.perimeter()).abs() < 1e-6);
}

#[test]
fn polygon_keeps_vertex_order() {
    let points = pts(&[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)]);
    assert_eq!(Polygon::new(points.clone()).points(), points.as_slice());
}

#[test]
fn polygon_rejects_fewer_than_three_vertices() {
    for count in 0..3 {
        let points = pts(&[(0.0, 0.0), (1.0, 0.0)][..count.min(2)]);
        let err = Polygon::try_new(points).unwrap_err();
        assert!(err.is_too_few_vertices());
        assert!(!err.is_invalid_radius());
    }
}

#[test]
#[should_panic(expected = "polygon needs at least 3 vertices, got 2")]
fn polygon_new_panics_on_two_vertices() {
    let _ = Polygon::new(pts(&[(0.0, 0.0), (1.0, 0.0)]));
}

// --- Shape trait ---

#[test]
fn shapes_work_through_trait_objects() {
    let shapes: Vec<Box<dyn Shape>> = vec![
        Box::new(Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 2.0))),
        Box::new(Circle::new(Point::default(), 1.0)),
        Box::new(Polygon::new(pts(&[(0.0, 0.0), (2.0, 0.0), (0.0, 2.0)]))),
    ];
    let total: f64 = shapes.iter().map(|s| s.area()).sum();
    assert_close(total, 4.0 + PI + 2.0);
}

#[test]
fn error_message_describes_problem() {
    let err = Polygon::try_new(Vec::new()).unwrap_err();
    assert!(
        err.to_string()
            .starts_with("polygon needs at least 3 vertices, got 0")
    );
}
