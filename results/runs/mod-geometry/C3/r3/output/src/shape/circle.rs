//! Circles.

use std::f64::consts::PI;

use crate::{Point, Shape, ShapeError};

/// A circle given by its center and radius.
///
/// A radius of zero is allowed and yields a degenerate circle with zero area
/// and perimeter.
///
/// # Examples
///
/// ```
/// use geom::{Circle, Point, Shape};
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
    /// Creates a circle around `center` with the given `radius`.
    ///
    /// # Panics
    ///
    /// Panics if `radius` is negative, infinite or NaN. Use
    /// [`Circle::try_new`] for unchecked input.
    #[must_use]
    pub fn new(center: Point, radius: f64) -> Self {
        match Self::try_new(center, radius) {
            Ok(circle) => circle,
            Err(err) => panic!("invalid circle with radius {radius}: {err}"),
        }
    }

    /// Creates a circle around `center` with the given `radius`, validating it.
    ///
    /// # Errors
    ///
    /// Returns an error for which [`ShapeError::is_invalid_radius`] holds if
    /// `radius` is negative, infinite or NaN.
    pub fn try_new(center: Point, radius: f64) -> Result<Self, ShapeError> {
        if radius.is_finite() && radius >= 0.0 {
            Ok(Self { center, radius })
        } else {
            Err(ShapeError::invalid_radius())
        }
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
