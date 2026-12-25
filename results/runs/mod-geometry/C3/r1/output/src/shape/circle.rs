//! Circles.

use std::f64::consts::PI;

use super::{Shape, ShapeError};
use crate::Point;

/// A circle given by its center and radius.
///
/// A radius of zero is allowed and yields a degenerate circle.
///
/// # Examples
///
/// ```
/// use geom::{Circle, Point, Shape};
///
/// let c = Circle::new(Point::new(0.0, 0.0), 2.0);
/// assert_eq!(c.area(), 4.0 * std::f64::consts::PI);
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
    /// Panics if `radius` is negative, infinite or NaN. Use
    /// [`Circle::try_new`] to handle this as an error.
    #[must_use]
    pub fn new(center: Point, radius: f64) -> Self {
        let Ok(circle) = Self::try_new(center, radius) else {
            panic!("invalid Circle: radius must be finite and non-negative, got {radius}");
        };
        circle
    }

    /// Creates a circle centered at `center` with the given `radius`.
    ///
    /// # Errors
    ///
    /// Returns an error for which [`ShapeError::is_invalid_radius`] is `true`
    /// if `radius` is negative, infinite or NaN.
    pub fn try_new(center: Point, radius: f64) -> Result<Self, ShapeError> {
        if radius.is_finite() && radius >= 0.0 {
            Ok(Self { center, radius })
        } else {
            Err(ShapeError::invalid_radius(radius))
        }
    }

    /// Returns the center point.
    #[must_use]
    pub fn center(&self) -> Point {
        self.center
    }

    /// Returns the radius.
    #[must_use]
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
