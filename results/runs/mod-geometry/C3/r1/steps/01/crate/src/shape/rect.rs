//! Axis-aligned rectangles.

use super::{Shape, ShapeError};
use crate::Point;

/// An axis-aligned rectangle spanned by two opposite corners.
///
/// The `min` corner has the smaller coordinates and the `max` corner the
/// larger ones. Degenerate rectangles (zero width or height) are allowed.
///
/// # Examples
///
/// ```
/// use geom::{Point, Rect, Shape};
///
/// let r = Rect::new(Point::new(1.0, 1.0), Point::new(4.0, 3.0));
/// assert_eq!(r.width(), 3.0);
/// assert_eq!(r.area(), 6.0);
/// assert_eq!(r.perimeter(), 10.0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    min: Point,
    max: Point,
}

impl Rect {
    /// Creates a rectangle from its `min` and `max` corners.
    ///
    /// # Panics
    ///
    /// Panics if `min` is greater than `max` in either coordinate, or if any
    /// coordinate is NaN. Use [`Rect::try_new`] to handle this as an error.
    #[must_use]
    pub fn new(min: Point, max: Point) -> Self {
        let Ok(rect) = Self::try_new(min, max) else {
            panic!("invalid Rect: min {min} must not exceed max {max}");
        };
        rect
    }

    /// Creates a rectangle from its `min` and `max` corners.
    ///
    /// # Errors
    ///
    /// Returns an error for which [`ShapeError::is_inverted_corners`] is
    /// `true` if `min` is greater than `max` in either coordinate, or if any
    /// coordinate is NaN.
    pub fn try_new(min: Point, max: Point) -> Result<Self, ShapeError> {
        if min.x() <= max.x() && min.y() <= max.y() {
            Ok(Self { min, max })
        } else {
            Err(ShapeError::inverted_corners())
        }
    }

    /// Returns the corner with the smaller coordinates.
    #[must_use]
    pub fn min(&self) -> Point {
        self.min
    }

    /// Returns the corner with the larger coordinates.
    #[must_use]
    pub fn max(&self) -> Point {
        self.max
    }

    /// Returns the extent along the x axis.
    #[must_use]
    pub fn width(&self) -> f64 {
        self.max.x() - self.min.x()
    }

    /// Returns the extent along the y axis.
    #[must_use]
    pub fn height(&self) -> f64 {
        self.max.y() - self.min.y()
    }
}

impl Shape for Rect {
    fn area(&self) -> f64 {
        self.width() * self.height()
    }

    fn perimeter(&self) -> f64 {
        2.0 * (self.width() + self.height())
    }
}
