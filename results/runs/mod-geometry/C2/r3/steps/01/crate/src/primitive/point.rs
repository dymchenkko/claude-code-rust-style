use std::fmt;
use std::ops::{Add, Sub};

use super::Vector;

/// A location in the 2D plane.
///
/// # Examples
///
/// ```
/// use geom::{Point, Vector};
///
/// let p = Point::new(1.0, 2.0);
/// let q = Point::new(4.0, 6.0);
/// assert_eq!(q - p, Vector::new(3.0, 4.0));
/// assert_eq!(p + Vector::new(3.0, 4.0), q);
/// assert_eq!(q - Vector::new(3.0, 4.0), p);
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Point {
    x: f64,
    y: f64,
}

impl Point {
    /// Creates a point at `(x, y)`.
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// Returns the x coordinate.
    #[must_use]
    pub const fn x(self) -> f64 {
        self.x
    }

    /// Returns the y coordinate.
    #[must_use]
    pub const fn y(self) -> f64 {
        self.y
    }
}

impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {})", self.x, self.y)
    }
}

/// The displacement from `rhs` to `self`.
impl Sub for Point {
    type Output = Vector;

    fn sub(self, rhs: Self) -> Vector {
        Vector::new(self.x - rhs.x, self.y - rhs.y)
    }
}

/// Moves the point by `rhs`.
impl Add<Vector> for Point {
    type Output = Self;

    fn add(self, rhs: Vector) -> Self {
        Self::new(self.x + rhs.x(), self.y + rhs.y())
    }
}

/// Moves the point by the opposite of `rhs`.
impl Sub<Vector> for Point {
    type Output = Self;

    fn sub(self, rhs: Vector) -> Self {
        Self::new(self.x - rhs.x(), self.y - rhs.y())
    }
}

#[cfg(test)]
#[expect(
    clippy::float_cmp,
    reason = "test values are exactly representable, so exact comparison is intended"
)]
mod tests {
    use super::*;

    #[test]
    fn accessors_return_coordinates() {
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
        let v = Point::new(5.0, 7.0) - Point::new(2.0, 3.0);
        assert_eq!(v, Vector::new(3.0, 4.0));
    }

    #[test]
    fn point_plus_vector_is_point() {
        let p = Point::new(1.0, 2.0) + Vector::new(-3.0, 0.5);
        assert_eq!(p, Point::new(-2.0, 2.5));
    }

    #[test]
    fn point_minus_vector_is_point() {
        let p = Point::new(1.0, 2.0) - Vector::new(-3.0, 0.5);
        assert_eq!(p, Point::new(4.0, 1.5));
    }

    #[test]
    fn add_then_sub_round_trips() {
        let p = Point::new(0.25, 0.5);
        let v = Vector::new(2.0, -8.0);
        assert_eq!((p + v) - v, p);
        assert_eq!((p + v) - p, v);
    }

    #[test]
    fn display_formats_as_pair() {
        assert_eq!(Point::new(1.0, -2.5).to_string(), "(1, -2.5)");
    }
}
