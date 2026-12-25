//! Behavior of `Point` and `Vector` arithmetic.

#![expect(
    clippy::float_cmp,
    reason = "compared values are exactly representable in f64"
)]

use geom::{Point, Vector};

#[test]
fn point_minus_point_is_displacement_back_to_point() {
    let a = Point::new(1.5, -2.0);
    let b = Point::new(-4.0, 7.25);
    assert_eq!(a + (b - a), b);
    assert_eq!(b - (b - a), a);
}

#[test]
fn point_difference_is_antisymmetric() {
    let a = Point::new(1.0, 2.0);
    let b = Point::new(5.0, -1.0);
    assert_eq!(a - b, -(b - a));
}

#[test]
fn adding_then_subtracting_vector_is_identity() {
    let p = Point::new(3.0, 4.0);
    let v = Vector::new(-1.25, 0.5);
    assert_eq!(p + v - v, p);
}

#[test]
fn vector_addition_and_subtraction_are_inverse() {
    let u = Vector::new(2.0, -3.0);
    let v = Vector::new(0.5, 8.0);
    assert_eq!(u + v - v, u);
    assert_eq!(u + v, v + u);
    assert_eq!(u - u, Vector::default());
}

#[test]
fn scaling_scales_length() {
    let v = Vector::new(3.0, 4.0);
    assert_eq!((v * 2.5).length(), 12.5);
    assert_eq!((v * -1.0), -v);
    assert_eq!((-v).length(), v.length());
}

#[test]
fn length_matches_pythagoras() {
    assert_eq!(Vector::new(3.0, 4.0).length(), 5.0);
    assert_eq!(Vector::new(-5.0, 12.0).length(), 13.0);
    assert_eq!(Vector::default().length(), 0.0);
}

#[test]
fn length_does_not_overflow_for_large_components() {
    let v = Vector::new(1e200, 1e200);
    assert!(v.length().is_finite());
}

#[test]
fn dot_of_self_is_squared_length() {
    let v = Vector::new(1.5, -2.5);
    assert!((v.dot(v) - v.length().powi(2)).abs() < 1e-12);
}

#[test]
fn dot_of_perpendicular_vectors_is_zero() {
    let v = Vector::new(2.0, 7.0);
    let perpendicular = Vector::new(-7.0, 2.0);
    assert_eq!(v.dot(perpendicular), 0.0);
}

#[test]
fn dot_sign_reflects_angle() {
    let v = Vector::new(1.0, 0.0);
    assert!(v.dot(Vector::new(1.0, 1.0)) > 0.0);
    assert!(v.dot(Vector::new(-1.0, 1.0)) < 0.0);
}

#[test]
fn display_honors_precision() {
    assert_eq!(Point::new(1.0, 2.5).to_string(), "(1, 2.5)");
    assert_eq!(format!("{:.2}", Vector::new(1.0, -0.5)), "(1.00, -0.50)");
}
