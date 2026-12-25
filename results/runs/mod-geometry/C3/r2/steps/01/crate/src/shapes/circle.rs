//! Circles.

use std::f64::consts::PI;

use super::Shape;
use super::error::{ErrorKind, ShapeError};
use crate::Point;

/// A circle given by its center and radius.
///
/// The radius is always non-negative. A radius of zero is allowed.
///
/// # Examples
///
/// ```
/// use geom::{Circle, Point};
///
/// let c = Circle::new(Point::new(1.0, 2.0), 2.0);
/// assert_eq!(c.radius(), 2.0);
/// assert_eq!(c.area(), 4.0 * std::f64::consts::PI);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    center: Point,
    radius: f64,
}

impl Circle {
    /// Creates a circle around `center` with the given `radius`.
    ///
    /// # Panics
    ///
    /// Panics if `radius` is negative or NaN. Use [`Circle::try_new`] to
    /// handle this case without panicking.
    #[must_use]
    pub fn new(center: Point, radius: f64) -> Self {
        match validate(center, radius) {
            Ok(circle) => circle,
            Err(kind) => panic!("{kind}"),
        }
    }

    /// Creates a circle around `center`, if `radius` is valid.
    ///
    /// # Errors
    ///
    /// Returns an error for which [`ShapeError::is_invalid_radius`] is `true`
    /// if `radius` is negative or NaN.
    pub fn try_new(center: Point, radius: f64) -> Result<Self, ShapeError> {
        validate(center, radius).map_err(ShapeError::new)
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

    /// Returns the area of the circle.
    #[must_use]
    pub fn area(&self) -> f64 {
        PI * self.radius * self.radius
    }

    /// Returns the circumference of the circle.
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

fn validate(center: Point, radius: f64) -> Result<Circle, ErrorKind> {
    // Written as `>=` so that a NaN radius is rejected too.
    if radius >= 0.0 {
        Ok(Circle { center, radius })
    } else {
        Err(ErrorKind::InvalidRadius(radius))
    }
}
