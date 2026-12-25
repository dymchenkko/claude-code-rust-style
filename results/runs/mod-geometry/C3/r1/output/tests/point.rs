//! Tests for `Point` and `Vector` arithmetic.

#![expect(
    clippy::float_cmp,
    reason = "inputs are chosen so expected results are exactly representable"
)]

use geom::{Point, Vector};

const EPS: f64 = 1e-12;

#[test]
fn accessors_return_constructor_arguments() {
    let p = Point::new(1.5, -2.0);
    let v = Vector::new(-3.0, 0.25);
    assert_eq!((p.x(), p.y()), (1.5, -2.0));
    assert_eq!((v.x(), v.y()), (-3.0, 0.25));
}

#[test]
fn point_difference_is_displacement_between_points() {
    let a = Point::new(1.0, 2.0);
    let b = Point::new(4.0, 6.0);
    assert_eq!(b - a, Vector::new(3.0, 4.0));
    assert_eq!(a - b, -(b - a));
}

#[test]
fn adding_then_subtracting_vector_round_trips() {
    let p = Point::new(-1.0, 7.0);
    let v = Vector::new(2.5, -3.0);
    assert_eq!((p + v) - p, v);
    assert_eq!((p + v) - v, p);
    assert_eq!(p - v, p + -v);
}

#[test]
fn vector_addition_and_subtraction_are_inverse() {
    let u = Vector::new(1.0, 2.0);
    let v = Vector::new(-4.0, 0.5);
    assert_eq!(u + v, v + u);
    assert_eq!((u + v) - v, u);
    assert_eq!(u - u, Vector::default());
}

#[test]
fn scaling_scales_length() {
    let v = Vector::new(3.0, 4.0);
    assert!(((v * 2.5).length() - 12.5).abs() < EPS);
    assert!(((v * -1.0) - -v).length() < EPS);
}

#[test]
fn length_of_3_4_vector_is_5() {
    assert_eq!(Vector::new(3.0, 4.0).length(), 5.0);
    assert_eq!(Vector::new(-3.0, -4.0).length(), 5.0);
}

#[test]
fn length_does_not_overflow_for_huge_components() {
    let v = Vector::new(1e200, 1e200);
    assert!(v.length().is_finite());
}

#[test]
fn dot_product_properties() {
    let u = Vector::new(2.0, 3.0);
    let v = Vector::new(-1.0, 5.0);
    assert_eq!(u.dot(v), v.dot(u));
    assert!((u.dot(u) - u.length().powi(2)).abs() < EPS);
    // Perpendicular vectors.
    assert_eq!(u.dot(Vector::new(-3.0, 2.0)), 0.0);
}

#[test]
fn display_shows_coordinates() {
    assert_eq!(Point::new(1.0, -2.5).to_string(), "(1, -2.5)");
    assert_eq!(Vector::new(0.5, 3.0).to_string(), "<0.5, 3>");
}
