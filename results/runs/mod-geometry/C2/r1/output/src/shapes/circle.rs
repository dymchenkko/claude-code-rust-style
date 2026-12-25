use std::f64::consts::PI;

use crate::{Point, Shape};

/// A circle, given by its center and radius.
///
/// A radius of zero is allowed and describes a single point.
///
/// # Examples
///
/// ```
/// use geom::{Circle, Point};
/// use std::f64::consts::PI;
///
/// let c = Circle::new(Point::new(0.0, 0.0), 2.0);
/// assert_eq!(c.area(), 4.0 * PI);
/// assert_eq!(c.perimeter(), 4.0 * PI);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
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
    ///
    /// # Examples
    ///
    /// ```
    /// use geom::{Circle, Point};
    ///
    /// let c = Circle::new(Point::new(1.0, 2.0), 3.0);
    /// assert_eq!(c.center(), Point::new(1.0, 2.0));
    /// assert_eq!(c.radius(), 3.0);
    /// ```
    #[must_use]
    pub fn new(center: Point, radius: f64) -> Self {
        assert!(
            radius >= 0.0,
            "Circle::new: radius must be non-negative, got {radius}"
        );
        Self { center, radius }
    }

    /// Returns the center point.
    #[must_use]
    pub const fn center(&self) -> Point {
        self.center
    }

    /// Returns the radius.
    #[must_use]
    pub const fn radius(&self) -> f64 {
        self.radius
    }

    /// Returns the area, `π r²`.
    #[must_use]
    pub fn area(&self) -> f64 {
        PI * self.radius * self.radius
    }

    /// Returns the circumference, `2 π r`.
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
mod tests {
    use super::*;

    fn approx_eq(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
    }

    #[test]
    fn unit_circle() {
        let c = Circle::new(Point::new(5.0, -5.0), 1.0);
        assert!(approx_eq(c.area(), PI));
        assert!(approx_eq(c.perimeter(), 2.0 * PI));
    }

    #[test]
    fn measurements_scale_with_radius() {
        let c = Circle::new(Point::default(), 3.0);
        assert!(approx_eq(c.area(), 9.0 * PI));
        assert!(approx_eq(c.perimeter(), 6.0 * PI));
    }

    #[test]
    fn trait_matches_inherent() {
        let c = Circle::new(Point::default(), 2.5);
        let s: &dyn Shape = &c;
        assert!(approx_eq(s.area(), c.area()));
        assert!(approx_eq(s.perimeter(), c.perimeter()));
    }

    #[test]
    fn zero_radius_is_allowed() {
        let c = Circle::new(Point::new(1.0, 1.0), 0.0);
        assert!(approx_eq(c.area(), 0.0));
        assert!(approx_eq(c.perimeter(), 0.0));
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
