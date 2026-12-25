//! The [`Point`] type.

use std::fmt;
use std::ops::{Add, Sub};

use super::Vector;

/// A location in the 2D plane.
///
/// Points and [`Vector`]s are distinct types: subtracting two points yields
/// the vector between them, and adding a vector to a point moves it.
///
/// # Examples
///
/// ```
/// use geom::{Point, Vector};
///
/// let a = Point::new(1.0, 2.0);
/// let b = Point::new(4.0, 6.0);
/// assert_eq!(b - a, Vector::new(3.0, 4.0));
/// assert_eq!(a + (b - a), b);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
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

impl Sub for Point {
    type Output = Vector;

    fn sub(self, rhs: Self) -> Vector {
        Vector::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Add<Vector> for Point {
    type Output = Self;

    fn add(self, rhs: Vector) -> Self {
        Self::new(self.x + rhs.x(), self.y + rhs.y())
    }
}

impl Sub<Vector> for Point {
    type Output = Self;

    fn sub(self, rhs: Vector) -> Self {
        Self::new(self.x - rhs.x(), self.y - rhs.y())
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
        assert_eq!(
            Point::new(5.0, 7.0) - Point::new(2.0, 3.0),
            Vector::new(3.0, 4.0)
        );
    }

    #[test]
    fn point_plus_vector() {
        assert_eq!(
            Point::new(1.0, 2.0) + Vector::new(3.0, -4.0),
            Point::new(4.0, -2.0)
        );
    }

    #[test]
    fn point_minus_vector() {
        assert_eq!(
            Point::new(1.0, 2.0) - Vector::new(3.0, -4.0),
            Point::new(-2.0, 6.0)
        );
    }

    #[test]
    fn display() {
        assert_eq!(Point::new(1.0, -2.5).to_string(), "(1, -2.5)");
    }
}
