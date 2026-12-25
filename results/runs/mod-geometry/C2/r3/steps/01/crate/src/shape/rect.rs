use crate::primitive::Point;

use super::Shape;

/// An axis-aligned rectangle.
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
    /// Creates a rectangle from its minimum and maximum corners.
    ///
    /// `min` is the corner with the smaller coordinates and `max` the corner
    /// with the larger ones. Degenerate rectangles, where `min` and `max`
    /// share an x or y coordinate, are allowed and have zero area.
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

#[cfg(test)]
#[expect(
    clippy::float_cmp,
    reason = "test values are exactly representable, so exact comparison is intended"
)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
        Rect::new(Point::new(x0, y0), Point::new(x1, y1))
    }

    #[test]
    fn accessors() {
        let r = rect(-1.0, 2.0, 3.0, 7.0);
        assert_eq!(r.min(), Point::new(-1.0, 2.0));
        assert_eq!(r.max(), Point::new(3.0, 7.0));
        assert_eq!(r.width(), 4.0);
        assert_eq!(r.height(), 5.0);
    }

    #[test]
    fn area_and_perimeter() {
        let r = rect(-1.0, 2.0, 3.0, 7.0);
        assert_eq!(Shape::area(&r), 20.0);
        assert_eq!(Shape::perimeter(&r), 18.0);
    }

    #[test]
    fn degenerate_rect_has_zero_area() {
        let r = rect(1.0, 1.0, 1.0, 5.0);
        assert_eq!(r.area(), 0.0);
        assert_eq!(r.perimeter(), 8.0);
    }

    #[test]
    #[should_panic(expected = "must not exceed")]
    fn inverted_x_panics() {
        let _ = rect(2.0, 0.0, 1.0, 1.0);
    }

    #[test]
    #[should_panic(expected = "must not exceed")]
    fn inverted_y_panics() {
        let _ = rect(0.0, 2.0, 1.0, 1.0);
    }

    #[test]
    #[should_panic(expected = "must not exceed")]
    fn nan_panics() {
        let _ = rect(f64::NAN, 0.0, 1.0, 1.0);
    }
}
