//! The [`Rect`] type.

use crate::primitives::Point;
use crate::shapes::Shape;

/// An axis-aligned rectangle.
///
/// ```
/// use geom::{Point, Rect, Shape};
///
/// let r = Rect::new(Point::new(0.0, 0.0), Point::new(3.0, 2.0));
/// assert_eq!(r.area(), 6.0);
/// assert_eq!(r.perimeter(), 10.0);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    min: Point,
    max: Point,
}

impl Rect {
    /// Creates a rectangle spanning from the `min` corner to the `max` corner.
    ///
    /// # Panics
    ///
    /// Panics if either coordinate of `min` is greater than the corresponding
    /// coordinate of `max`, or if any coordinate is NaN.
    pub fn new(min: Point, max: Point) -> Self {
        assert!(
            min.x() <= max.x() && min.y() <= max.y(),
            "Rect min {min:?} must not exceed max {max:?}"
        );
        Self { min, max }
    }

    /// Returns the corner with the smaller coordinates.
    pub fn min(&self) -> Point {
        self.min
    }

    /// Returns the corner with the larger coordinates.
    pub fn max(&self) -> Point {
        self.max
    }

    /// Returns the extent along the x axis.
    pub fn width(&self) -> f64 {
        self.max.x() - self.min.x()
    }

    /// Returns the extent along the y axis.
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
mod tests {
    use super::*;

    #[test]
    fn accessors() {
        let r = Rect::new(Point::new(-1.0, 2.0), Point::new(3.0, 7.0));
        assert_eq!(r.min(), Point::new(-1.0, 2.0));
        assert_eq!(r.max(), Point::new(3.0, 7.0));
        assert_eq!(r.width(), 4.0);
        assert_eq!(r.height(), 5.0);
    }

    #[test]
    fn area_and_perimeter() {
        let r = Rect::new(Point::new(-1.0, 2.0), Point::new(3.0, 7.0));
        assert_eq!(r.area(), 20.0);
        assert_eq!(r.perimeter(), 18.0);
    }

    #[test]
    fn degenerate_rect_has_zero_area() {
        let p = Point::new(1.0, 1.0);
        let r = Rect::new(p, p);
        assert_eq!(r.area(), 0.0);
        assert_eq!(r.perimeter(), 0.0);
    }

    #[test]
    #[should_panic(expected = "must not exceed")]
    fn new_panics_when_min_exceeds_max() {
        Rect::new(Point::new(2.0, 0.0), Point::new(1.0, 1.0));
    }
}
