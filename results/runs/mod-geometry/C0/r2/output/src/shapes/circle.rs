use std::f64::consts::PI;

use super::Shape;
use crate::primitives::Point;

/// A circle given by its center and radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    center: Point,
    radius: f64,
}

impl Circle {
    /// Creates a circle.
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

    /// The center of the circle.
    pub fn center(&self) -> Point {
        self.center
    }

    /// The radius of the circle.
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

    const EPS: f64 = 1e-12;

    #[test]
    fn area_and_perimeter() {
        let c = Circle::new(Point::new(5.0, -3.0), 2.0);
        assert!((c.area() - 4.0 * PI).abs() < EPS);
        assert!((c.perimeter() - 4.0 * PI).abs() < EPS);
    }

    #[test]
    fn zero_radius() {
        let c = Circle::new(Point::default(), 0.0);
        assert_eq!(c.area(), 0.0);
        assert_eq!(c.perimeter(), 0.0);
    }

    #[test]
    #[should_panic(expected = "non-negative")]
    fn rejects_negative_radius() {
        Circle::new(Point::default(), -1.0);
    }

    #[test]
    #[should_panic(expected = "non-negative")]
    fn rejects_nan_radius() {
        Circle::new(Point::default(), f64::NAN);
    }
}
