use std::f64::consts::PI;

use crate::primitives::Point;
use crate::shapes::Shape;

/// A circle, described by its center and radius.
///
/// ```
/// use std::f64::consts::PI;
///
/// use geom::{Circle, Point, Shape};
///
/// let circle = Circle::new(Point::new(0.0, 0.0), 2.0);
/// assert_eq!(circle.area(), 4.0 * PI);
/// assert_eq!(circle.perimeter(), 4.0 * PI);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    center: Point,
    radius: f64,
}

impl Circle {
    /// Creates a circle centered at `center` with the given `radius`.
    ///
    /// A radius of zero is allowed.
    ///
    /// # Panics
    ///
    /// Panics if `radius` is negative or NaN.
    pub fn new(center: Point, radius: f64) -> Self {
        assert!(
            radius >= 0.0,
            "Circle::new: radius must be non-negative, got {radius}"
        );
        Self { center, radius }
    }

    /// Returns the center of the circle.
    pub fn center(&self) -> Point {
        self.center
    }

    /// Returns the radius of the circle.
    pub fn radius(&self) -> f64 {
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
mod tests {
    use super::*;
    use crate::test_util::assert_approx_eq;

    #[test]
    fn accessors() {
        let circle = Circle::new(Point::new(1.0, -1.0), 3.0);
        assert_eq!(circle.center(), Point::new(1.0, -1.0));
        assert_eq!(circle.radius(), 3.0);
    }

    #[test]
    fn area_and_perimeter() {
        let circle = Circle::new(Point::new(1.0, -1.0), 3.0);
        assert_approx_eq(circle.area(), 9.0 * PI);
        assert_approx_eq(circle.perimeter(), 6.0 * PI);
    }

    #[test]
    fn zero_radius() {
        let circle = Circle::new(Point::new(0.0, 0.0), 0.0);
        assert_eq!(circle.area(), 0.0);
        assert_eq!(circle.perimeter(), 0.0);
    }

    #[test]
    #[should_panic(expected = "radius must be non-negative")]
    fn new_panics_on_negative_radius() {
        Circle::new(Point::new(0.0, 0.0), -1.0);
    }

    #[test]
    #[should_panic(expected = "radius must be non-negative")]
    fn new_panics_on_nan_radius() {
        Circle::new(Point::new(0.0, 0.0), f64::NAN);
    }
}
