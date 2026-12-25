//! Axis-aligned rectangles.

use super::Shape;
use super::error::{ErrorKind, ShapeError};
use crate::Point;

/// An axis-aligned rectangle spanned by two opposite corners.
///
/// The invariant `min.x() <= max.x()` and `min.y() <= max.y()` always holds.
/// Degenerate rectangles with zero width or height are allowed.
///
/// # Examples
///
/// ```
/// use geom::{Point, Rect};
///
/// let r = Rect::new(Point::new(1.0, 1.0), Point::new(4.0, 3.0));
/// assert_eq!(r.width(), 3.0);
/// assert_eq!(r.height(), 2.0);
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
    /// Panics if `min` exceeds `max` on either axis, or if any coordinate is
    /// NaN. Use [`Rect::try_new`] to handle this case without panicking.
    #[must_use]
    pub fn new(min: Point, max: Point) -> Self {
        match validate(min, max) {
            Ok(rect) => rect,
            Err(kind) => panic!("{kind}"),
        }
    }

    /// Creates a rectangle from its `min` and `max` corners, if they are ordered.
    ///
    /// # Errors
    ///
    /// Returns an error for which [`ShapeError::is_inverted_rect`] is `true`
    /// if `min` exceeds `max` on either axis, or if any coordinate is NaN.
    ///
    /// # Examples
    ///
    /// ```
    /// use geom::{Point, Rect};
    ///
    /// let err = Rect::try_new(Point::new(2.0, 0.0), Point::new(1.0, 1.0)).unwrap_err();
    /// assert!(err.is_inverted_rect());
    /// ```
    pub fn try_new(min: Point, max: Point) -> Result<Self, ShapeError> {
        validate(min, max).map_err(ShapeError::new)
    }

    /// Returns the corner with the smaller coordinates.
    #[must_use]
    pub const fn min(&self) -> Point {
        self.min
    }

    /// Returns the corner with the larger coordinates.
    #[must_use]
    pub const fn max(&self) -> Point {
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

    /// Returns the area of the rectangle.
    #[must_use]
    pub fn area(&self) -> f64 {
        self.width() * self.height()
    }

    /// Returns the perimeter of the rectangle.
    #[must_use]
    pub fn perimeter(&self) -> f64 {
        2.0 * (self.width() + self.height())
    }
}

impl Shape for Rect {
    fn area(&self) -> f64 {
        Self::area(self)
    }

    fn perimeter(&self) -> f64 {
        Self::perimeter(self)
    }
}

fn validate(min: Point, max: Point) -> Result<Rect, ErrorKind> {
    // Written as `<=` checks so that NaN coordinates are rejected too.
    if min.x() <= max.x() && min.y() <= max.y() {
        Ok(Rect { min, max })
    } else {
        Err(ErrorKind::InvertedRect { min, max })
    }
}
