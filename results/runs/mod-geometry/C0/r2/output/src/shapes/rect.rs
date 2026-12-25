use super::Shape;
use crate::primitives::Point;

/// An axis-aligned rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    min: Point,
    max: Point,
}

impl Rect {
    /// Creates a rectangle from its corner with the smaller coordinates (`min`)
    /// and its corner with the larger coordinates (`max`).
    ///
    /// # Panics
    ///
    /// Panics if `min.x() > max.x()` or `min.y() > max.y()`.
    pub fn new(min: Point, max: Point) -> Self {
        assert!(
            min.x() <= max.x() && min.y() <= max.y(),
            "Rect::new: min {min:?} must not exceed max {max:?} in either coordinate"
        );
        Self { min, max }
    }

    /// The corner with the smaller coordinates.
    pub fn min(&self) -> Point {
        self.min
    }

    /// The corner with the larger coordinates.
    pub fn max(&self) -> Point {
        self.max
    }

    /// The extent along the x axis.
    pub fn width(&self) -> f64 {
        self.max.x() - self.min.x()
    }

    /// The extent along the y axis.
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
    fn area_and_perimeter() {
        let r = Rect::new(Point::new(1.0, -1.0), Point::new(4.0, 3.0));
        assert_eq!(r.width(), 3.0);
        assert_eq!(r.height(), 4.0);
        assert_eq!(r.area(), 12.0);
        assert_eq!(r.perimeter(), 14.0);
    }

    #[test]
    fn degenerate_rect_is_allowed() {
        let p = Point::new(2.0, 2.0);
        let r = Rect::new(p, p);
        assert_eq!(r.area(), 0.0);
        assert_eq!(r.perimeter(), 0.0);
    }

    #[test]
    #[should_panic(expected = "must not exceed max")]
    fn rejects_swapped_corners() {
        Rect::new(Point::new(1.0, 1.0), Point::new(0.0, 2.0));
    }
}
