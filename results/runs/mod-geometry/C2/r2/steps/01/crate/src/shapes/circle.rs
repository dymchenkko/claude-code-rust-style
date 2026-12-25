//! The [`Circle`] type.

use std::f64::consts::PI;

use super::Shape;
use crate::primitives::Point;

/// A circle given by its center and radius.
///
/// # Examples
///
/// ```
/// use geom::{Circle, Point, Shape};
///
/// let c = Circle::new(Point::new(0.0, 0.0), 2.0);
/// assert_eq!(c.area(), 4.0 * std::f64::consts::PI);
/// assert_eq!(c.perimeter(), 4.0 * std::f64::consts::PI);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    center: Point,
    radius: f64,
}

impl Circle {
    /// Creates a circle with the given `center` and `radius`.
    ///
    /// A radius of zero is allowed.
    ///
    /// # Panics
    ///
    /// Panics if `radius` is negative or NaN.
    #[must_use]
    pub fn new(center: Point, radius: f64) -> Self {
        assert!(
            radius >= 0.0,
            "Circle::new: radius must be non-negative, got {radius}"
        );
        Self { center, radius }
    }

    /// Returns the center of the circle.
    #[must_use]
    pub const fn center(&self) -> Point {
        self.center
    }

    /// Returns the radius of the circle.
    #[must_use]
    pub const fn radius(&self) -> f64 {
        self.radius
    }
}

impl Shape for Circle {
    fn area(&self) -> f64 {
        PI * self.radius * self.radius
    }

    fn perimeter(&self) -> f64 {
        2.0 * PI * self.radius
    }
}

#[cfg(test)]
#[expect(
    clippy::float_cmp,
    reason = "expected values are exactly representable"
)]
mod tests {
    use super::*;

    #[test]
    fn accessors() {
        let c = Circle::new(Point::new(1.0, 2.0), 3.0);
        assert_eq!(c.center(), Point::new(1.0, 2.0));
        assert_eq!(c.radius(), 3.0);
    }

    #[test]
    fn area_and_perimeter() {
        let c = Circle::new(Point::new(5.0, -5.0), 3.0);
        assert!((c.area() - 9.0 * PI).abs() < 1e-12);
        assert!((c.perimeter() - 6.0 * PI).abs() < 1e-12);
    }

    #[test]
    fn zero_radius_is_allowed() {
        let c = Circle::new(Point::default(), 0.0);
        assert_eq!(c.area(), 0.0);
        assert_eq!(c.perimeter(), 0.0);
    }

    #[test]
    #[should_panic(expected = "radius must be non-negative")]
    fn negative_radius_panics() {
        let _ = Circle::new(Point::default(), -1.0);
    }

    #[test]
    #[should_panic(expected = "radius must be non-negative")]
    fn nan_radius_panics() {
        let _ = Circle::new(Point::default(), f64::NAN);
    }
}
