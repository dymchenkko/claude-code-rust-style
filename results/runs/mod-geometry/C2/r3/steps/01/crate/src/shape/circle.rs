use std::f64::consts::PI;

use crate::primitive::Point;

use super::Shape;

/// A circle given by its center and radius.
///
/// # Examples
///
/// ```
/// use geom::{Circle, Point};
///
/// let c = Circle::new(Point::new(0.0, 0.0), 2.0);
/// assert!((c.area() - 4.0 * std::f64::consts::PI).abs() < 1e-12);
/// assert!((c.perimeter() - 4.0 * std::f64::consts::PI).abs() < 1e-12);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    center: Point,
    radius: f64,
}

impl Circle {
    /// Creates a circle centered at `center` with the given `radius`.
    ///
    /// A radius of zero is allowed and yields a degenerate circle.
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

    /// Returns the area of the circle, `π r²`.
    #[must_use]
    pub fn area(&self) -> f64 {
        PI * self.radius * self.radius
    }

    /// Returns the circumference of the circle, `2 π r`.
    #[must_use]
    pub fn perimeter(&self) -> f64 {
        2.0 * PI * self.radius
    }
}

impl Shape for Circle {
    fn area(&self) -> f64 {
        Self::area(self)
    }

    fn perimeter(&self) -> f64 {
        Self::perimeter(self)
    }
}

#[cfg(test)]
#[expect(
    clippy::float_cmp,
    reason = "test values are exactly representable, so exact comparison is intended"
)]
mod tests {
    use super::*;

    const EPS: f64 = 1e-12;

    #[test]
    fn accessors() {
        let c = Circle::new(Point::new(1.0, -1.0), 3.0);
        assert_eq!(c.center(), Point::new(1.0, -1.0));
        assert_eq!(c.radius(), 3.0);
    }

    #[test]
    fn area_and_perimeter() {
        let c = Circle::new(Point::new(1.0, -1.0), 3.0);
        assert!((Shape::area(&c) - 9.0 * PI).abs() < EPS);
        assert!((Shape::perimeter(&c) - 6.0 * PI).abs() < EPS);
    }

    #[test]
    fn zero_radius_is_allowed() {
        let c = Circle::new(Point::default(), 0.0);
        assert_eq!(c.area(), 0.0);
        assert_eq!(c.perimeter(), 0.0);
    }

    #[test]
    #[should_panic(expected = "non-negative")]
    fn negative_radius_panics() {
        let _ = Circle::new(Point::default(), -1.0);
    }

    #[test]
    #[should_panic(expected = "non-negative")]
    fn nan_radius_panics() {
        let _ = Circle::new(Point::default(), f64::NAN);
    }
}
