use std::ops::{Add, Sub};

use super::Vector;

/// A location in the 2D plane.
///
/// Subtracting two points yields the [`Vector`] between them, and a point can
/// be offset by adding or subtracting a vector.
///
/// ```
/// use geom::{Point, Vector};
///
/// let a = Point::new(1.0, 2.0);
/// let b = Point::new(4.0, 6.0);
/// assert_eq!(b - a, Vector::new(3.0, 4.0));
/// assert_eq!(a + (b - a), b);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    x: f64,
    y: f64,
}

impl Point {
    /// Creates a point at `(x, y)`.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// Returns the x coordinate.
    pub const fn x(self) -> f64 {
        self.x
    }

    /// Returns the y coordinate.
    pub const fn y(self) -> f64 {
        self.y
    }
}

impl Sub for Point {
    type Output = Vector;

    fn sub(self, other: Point) -> Vector {
        Vector::new(self.x - other.x, self.y - other.y)
    }
}

impl Add<Vector> for Point {
    type Output = Point;

    fn add(self, offset: Vector) -> Point {
        Point::new(self.x + offset.x(), self.y + offset.y())
    }
}

impl Sub<Vector> for Point {
    type Output = Point;

    fn sub(self, offset: Vector) -> Point {
        Point::new(self.x - offset.x(), self.y - offset.y())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_stores_coordinates() {
        let p = Point::new(1.5, -2.0);
        assert_eq!(p.x(), 1.5);
        assert_eq!(p.y(), -2.0);
    }

    #[test]
    fn default_is_origin() {
        assert_eq!(Point::default(), Point::new(0.0, 0.0));
    }

    #[test]
    fn point_minus_point_is_vector() {
        let v = Point::new(4.0, 6.0) - Point::new(1.0, 2.0);
        assert_eq!(v, Vector::new(3.0, 4.0));
    }

    #[test]
    fn point_plus_vector_is_point() {
        let p = Point::new(1.0, 2.0) + Vector::new(3.0, -4.0);
        assert_eq!(p, Point::new(4.0, -2.0));
    }

    #[test]
    fn point_minus_vector_is_point() {
        let p = Point::new(1.0, 2.0) - Vector::new(3.0, -4.0);
        assert_eq!(p, Point::new(-2.0, 6.0));
    }

    #[test]
    fn adding_difference_recovers_point() {
        let a = Point::new(-1.0, 7.0);
        let b = Point::new(3.0, 2.5);
        assert_eq!(a + (b - a), b);
        assert_eq!(b - (b - a), a);
    }
}
