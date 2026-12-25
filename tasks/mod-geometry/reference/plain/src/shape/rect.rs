use super::Shape;
use crate::Point;

/// An axis-aligned rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    min: Point,
    max: Point,
}

impl Rect {
    /// Creates a rectangle from its smaller and larger corners.
    ///
    /// # Panics
    ///
    /// Panics if `min` is not below and to the left of `max`.
    pub fn new(min: Point, max: Point) -> Self {
        assert!(min.x() <= max.x() && min.y() <= max.y(), "Rect::new: min must not exceed max");
        Self { min, max }
    }
}

impl Shape for Rect {
    fn area(&self) -> f64 {
        let d = self.max - self.min;
        d.x() * d.y()
    }

    fn perimeter(&self) -> f64 {
        let d = self.max - self.min;
        2.0 * (d.x() + d.y())
    }
}
