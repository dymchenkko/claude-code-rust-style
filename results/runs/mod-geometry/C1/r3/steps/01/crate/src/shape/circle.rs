use std::f64::consts::PI;

use crate::primitive::Point;
use crate::shape::Shape;

/// A circle defined by its center and radius.
///
/// ```
/// use geom::{Circle, Point, Shape};
///
/// let c = Circle::new(Point::new(0.0, 0.0), 2.0);
/// assert_eq!(c.area(), 4.0 * std::f64::consts::PI);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    center: Point,
    radius: f64,
}

impl Circle {
    /// Creates a circle centered at `center` with the given `radius`.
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

    /// Returns the center point.
    pub fn center(&self) -> Point {
        self.center
    }

    /// Returns the radius.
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

    #[test]
    fn accessors() {
        let c = Circle::new(Point::new(1.0, -1.0), 3.0);
        assert_eq!(c.center(), Point::new(1.0, -1.0));
        assert_eq!(c.radius(), 3.0);
    }

    #[test]
    fn area_and_perimeter() {
        let c = Circle::new(Point::new(1.0, -1.0), 3.0);
        assert_eq!(c.area(), 9.0 * PI);
        assert_eq!(c.perimeter(), 6.0 * PI);
    }

    #[test]
    fn zero_radius() {
        let c = Circle::new(Point::new(0.0, 0.0), 0.0);
        assert_eq!(c.area(), 0.0);
        assert_eq!(c.perimeter(), 0.0);
    }

    #[test]
    #[should_panic(expected = "non-negative")]
    fn new_panics_on_negative_radius() {
        Circle::new(Point::new(0.0, 0.0), -1.0);
    }

    #[test]
    #[should_panic(expected = "non-negative")]
    fn new_panics_on_nan_radius() {
        Circle::new(Point::new(0.0, 0.0), f64::NAN);
    }
}
