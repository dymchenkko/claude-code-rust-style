use crate::primitives::Point;
use crate::shapes::Shape;

/// An axis-aligned rectangle, described by its two extreme corners.
///
/// ```
/// use geom::{Point, Rect, Shape};
///
/// let rect = Rect::new(Point::new(1.0, 1.0), Point::new(4.0, 3.0));
/// assert_eq!(rect.width(), 3.0);
/// assert_eq!(rect.height(), 2.0);
/// assert_eq!(rect.area(), 6.0);
/// assert_eq!(rect.perimeter(), 10.0);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    min: Point,
    max: Point,
}

impl Rect {
    /// Creates a rectangle spanning from `min` to `max`.
    ///
    /// `min` is the corner with the smaller coordinates and `max` the corner
    /// with the larger ones. A rectangle with zero width or height is allowed.
    ///
    /// # Panics
    ///
    /// Panics if `min.x() > max.x()` or `min.y() > max.y()`, or if any
    /// coordinate is NaN.
    pub fn new(min: Point, max: Point) -> Self {
        assert!(
            min.x() <= max.x() && min.y() <= max.y(),
            "Rect::new: min {min:?} must not exceed max {max:?} in either coordinate"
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
        let rect = Rect::new(Point::new(-1.0, 2.0), Point::new(3.0, 7.0));
        assert_eq!(rect.min(), Point::new(-1.0, 2.0));
        assert_eq!(rect.max(), Point::new(3.0, 7.0));
        assert_eq!(rect.width(), 4.0);
        assert_eq!(rect.height(), 5.0);
    }

    #[test]
    fn area_and_perimeter() {
        let rect = Rect::new(Point::new(-1.0, 2.0), Point::new(3.0, 7.0));
        assert_eq!(rect.area(), 20.0);
        assert_eq!(rect.perimeter(), 18.0);
    }

    #[test]
    fn degenerate_rect_has_zero_area() {
        let rect = Rect::new(Point::new(0.0, 0.0), Point::new(5.0, 0.0));
        assert_eq!(rect.area(), 0.0);
        assert_eq!(rect.perimeter(), 10.0);
    }

    #[test]
    #[should_panic(expected = "must not exceed max")]
    fn new_panics_when_min_x_exceeds_max_x() {
        Rect::new(Point::new(2.0, 0.0), Point::new(1.0, 1.0));
    }

    #[test]
    #[should_panic(expected = "must not exceed max")]
    fn new_panics_when_min_y_exceeds_max_y() {
        Rect::new(Point::new(0.0, 2.0), Point::new(1.0, 1.0));
    }

    #[test]
    #[should_panic(expected = "must not exceed max")]
    fn new_panics_on_nan() {
        Rect::new(Point::new(f64::NAN, 0.0), Point::new(1.0, 1.0));
    }
}
