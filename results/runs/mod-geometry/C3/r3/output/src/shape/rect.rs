//! Axis-aligned rectangles.

use crate::{Point, Shape, ShapeError};

/// An axis-aligned rectangle spanned by two opposite corners.
///
/// `min` is the corner with the smaller coordinates and `max` the corner with
/// the larger ones. Degenerate rectangles (zero width or height) are allowed.
///
/// # Examples
///
/// ```
/// use geom::{Point, Rect, Shape};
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
    /// Creates the rectangle with corners `min` and `max`.
    ///
    /// # Panics
    ///
    /// Panics if `min.x() > max.x()`, `min.y() > max.y()`, or any coordinate
    /// is NaN. Use [`Rect::try_new`] for unchecked input.
    #[must_use]
    pub fn new(min: Point, max: Point) -> Self {
        match Self::try_new(min, max) {
            Ok(rect) => rect,
            Err(err) => panic!("invalid rectangle from {min} to {max}: {err}"),
        }
    }

    /// Creates the rectangle with corners `min` and `max`, validating them.
    ///
    /// # Errors
    ///
    /// Returns an error for which [`ShapeError::is_inverted_bounds`] holds if
    /// `min.x() > max.x()`, `min.y() > max.y()`, or any coordinate is NaN.
    pub fn try_new(min: Point, max: Point) -> Result<Self, ShapeError> {
        if min.x() <= max.x() && min.y() <= max.y() {
            Ok(Self { min, max })
        } else {
            Err(ShapeError::inverted_bounds())
        }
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

    /// Returns the area, `width * height`.
    #[must_use]
    pub fn area(&self) -> f64 {
        self.width() * self.height()
    }

    /// Returns the perimeter, `2 * (width + height)`.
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
