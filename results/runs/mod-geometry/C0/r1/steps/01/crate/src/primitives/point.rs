use std::ops::{Add, Sub};

use super::Vector;

/// A location in the plane.
///
/// Points and [`Vector`]s are distinct types: subtracting two points gives the
/// vector between them, and adding a vector to a point moves it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    x: f64,
    y: f64,
}

impl Point {
    /// Creates a point at `(x, y)`.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// The x coordinate.
    pub const fn x(self) -> f64 {
        self.x
    }

    /// The y coordinate.
    pub const fn y(self) -> f64 {
        self.y
    }
}

impl Sub for Point {
    type Output = Vector;

    fn sub(self, rhs: Point) -> Vector {
        Vector::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Add<Vector> for Point {
    type Output = Point;

    fn add(self, rhs: Vector) -> Point {
        Point::new(self.x + rhs.x(), self.y + rhs.y())
    }
}

impl Sub<Vector> for Point {
    type Output = Point;

    fn sub(self, rhs: Vector) -> Point {
        Point::new(self.x - rhs.x(), self.y - rhs.y())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accessors() {
        let p = Point::new(1.5, -2.0);
        assert_eq!(p.x(), 1.5);
        assert_eq!(p.y(), -2.0);
    }

    #[test]
    fn point_minus_point_is_vector() {
        let v = Point::new(4.0, 6.0) - Point::new(1.0, 2.0);
        assert_eq!(v, Vector::new(3.0, 4.0));
    }

    #[test]
    fn point_plus_vector() {
        assert_eq!(
            Point::new(1.0, 2.0) + Vector::new(3.0, -1.0),
            Point::new(4.0, 1.0)
        );
    }

    #[test]
    fn point_minus_vector() {
        assert_eq!(
            Point::new(1.0, 2.0) - Vector::new(3.0, -1.0),
            Point::new(-2.0, 3.0)
        );
    }

    #[test]
    fn round_trip() {
        let a = Point::new(-3.0, 7.0);
        let b = Point::new(2.0, 0.5);
        assert_eq!(a + (b - a), b);
    }
}
