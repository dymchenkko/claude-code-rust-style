//! Point and vector arithmetic.

#![expect(
    clippy::float_cmp,
    reason = "inputs are chosen so results are exactly representable"
)]

use geom::{Point, Vector};

#[test]
fn coordinates_round_trip() {
    let p = Point::new(1.5, -2.25);
    let v = Vector::new(-3.0, 0.5);
    assert_eq!((p.x(), p.y()), (1.5, -2.25));
    assert_eq!((v.x(), v.y()), (-3.0, 0.5));
}

#[test]
fn point_difference_is_displacement_between_them() {
    let a = Point::new(1.0, 2.0);
    let b = Point::new(4.0, -2.0);
    assert_eq!(b - a, Vector::new(3.0, -4.0));
    // Reversing the operands reverses the vector.
    assert_eq!(a - b, -(b - a));
}

#[test]
fn adding_difference_recovers_point() {
    let a = Point::new(0.25, -7.5);
    let b = Point::new(10.0, 3.0);
    assert_eq!(a + (b - a), b);
    assert_eq!(b - (b - a), a);
}

#[test]
fn subtracting_vector_undoes_adding_it() {
    let p = Point::new(2.0, 3.0);
    let v = Vector::new(-1.5, 4.0);
    assert_eq!(p + v - v, p);
    assert_eq!(p - v, p + -v);
}

#[test]
fn vector_addition_is_commutative_and_subtraction_inverts_it() {
    let u = Vector::new(1.0, 2.0);
    let v = Vector::new(-3.0, 0.5);
    assert_eq!(u + v, v + u);
    assert_eq!(u + v - v, u);
    assert_eq!(u - u, Vector::default());
}

#[test]
fn scaling_multiplies_length() {
    let v = Vector::new(3.0, 4.0);
    assert_eq!((v * 2.0).length(), 10.0);
    assert_eq!((v * -1.0), -v);
    assert_eq!((v * 0.0).length(), 0.0);
}

#[test]
fn length_matches_pythagoras() {
    assert_eq!(Vector::new(3.0, 4.0).length(), 5.0);
    assert_eq!(Vector::new(-5.0, 12.0).length(), 13.0);
    assert_eq!(Vector::default().length(), 0.0);
}

#[test]
fn length_does_not_overflow_for_large_components() {
    let v = Vector::new(3e200, 4e200);
    assert!((v.length() / 5e200 - 1.0).abs() < 1e-12);
}

#[test]
fn dot_product_properties() {
    let u = Vector::new(3.0, 4.0);
    let perp = Vector::new(-4.0, 3.0);
    assert_eq!(u.dot(perp), 0.0);
    assert_eq!(u.dot(u), u.length() * u.length());
    assert!(u.dot(u * 2.0) > 0.0);
    assert!(u.dot(-u) < 0.0);
    assert_eq!(u.dot(perp), perp.dot(u));
}

#[test]
fn display_formats() {
    assert_eq!(Point::new(1.0, -2.5).to_string(), "(1, -2.5)");
    assert_eq!(Vector::new(0.5, 3.0).to_string(), "<0.5, 3>");
}
