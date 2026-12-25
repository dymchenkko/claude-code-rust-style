//! The [`Rect`] type.

use super::Shape;
use crate::primitives::Point;

/// An axis-aligned rectangle.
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
    /// Creates a rectangle from its two opposite corners.
    ///
    /// `min` is the corner with the smaller coordinates and `max` the corner
    /// with the larger ones. Zero width or height is allowed.
    ///
    /// # Panics
    ///
    /// Panics if `min.x() > max.x()` or `min.y() > max.y()`, or if any
    /// coordinate is NaN.
    #[must_use]
    pub fn new(min: Point, max: Point) -> Self {
        assert!(
            min.x() <= max.x() && min.y() <= max.y(),
            "Rect::new: min {min} must not exceed max {max} on either axis"
        );
        Self { min, max }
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
}

impl Shape for Rect {
    fn area(&self) -> f64 {
        self.width() * self.height()
    }

    fn perimeter(&self) -> f64 {
        2.0 * (self.width() + self.height())
    }
}

#[cfg(test)]
#[expect(
    clippy::float_cmp,
    reason = "expected values are exactly representable"
)]
mod tests {
    use super::*;

    #[test]
    fn accessors() {
        let r = Rect::new(Point::new(-1.0, -2.0), Point::new(3.0, 5.0));
        assert_eq!(r.min(), Point::new(-1.0, -2.0));
        assert_eq!(r.max(), Point::new(3.0, 5.0));
        assert_eq!(r.width(), 4.0);
        assert_eq!(r.height(), 7.0);
    }

    #[test]
    fn area_and_perimeter() {
        let r = Rect::new(Point::new(-1.0, -2.0), Point::new(3.0, 5.0));
        assert_eq!(r.area(), 28.0);
        assert_eq!(r.perimeter(), 22.0);
    }

    #[test]
    fn degenerate_rect_is_allowed() {
        let r = Rect::new(Point::new(1.0, 1.0), Point::new(1.0, 4.0));
        assert_eq!(r.area(), 0.0);
        assert_eq!(r.perimeter(), 6.0);
    }

    #[test]
    #[should_panic(expected = "must not exceed max")]
    fn swapped_x_panics() {
        let _ = Rect::new(Point::new(2.0, 0.0), Point::new(1.0, 1.0));
    }

    #[test]
    #[should_panic(expected = "must not exceed max")]
    fn swapped_y_panics() {
        let _ = Rect::new(Point::new(0.0, 2.0), Point::new(1.0, 1.0));
    }

    #[test]
    #[should_panic(expected = "must not exceed max")]
    fn nan_panics() {
        let _ = Rect::new(Point::new(f64::NAN, 0.0), Point::new(1.0, 1.0));
    }
}
