use std::fmt;
use std::ops::{Add, Sub};

use super::Vector;

/// A position in the 2D plane.
///
/// A `Point` describes *where* something is; a [`Vector`] describes how far
/// and in which direction to move. The arithmetic operators enforce that
/// distinction: subtracting two points yields a vector, and adding a vector to
/// a point yields another point, while adding two points is not allowed.
///
/// # Examples
///
/// ```
/// use geom::{Point, Vector};
///
/// let a = Point::new(1.0, 2.0);
/// let b = Point::new(4.0, 6.0);
///
/// let offset: Vector = b - a;
/// assert_eq!(offset, Vector::new(3.0, 4.0));
/// assert_eq!(a + offset, b);
/// assert_eq!(b - offset, a);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    x: f64,
    y: f64,
}

impl Point {
    /// Creates a point at the coordinates `(x, y)`.
    ///
    /// # Examples
    ///
    /// ```
    /// use geom::Point;
    ///
    /// let p = Point::new(1.5, -2.0);
    /// assert_eq!(p.x(), 1.5);
    /// assert_eq!(p.y(), -2.0);
    /// ```
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// Returns the horizontal coordinate.
    #[must_use]
    pub const fn x(self) -> f64 {
        self.x
    }

    /// Returns the vertical coordinate.
    #[must_use]
    pub const fn y(self) -> f64 {
        self.y
    }
}

/// Formats the point as `(x, y)`, applying any precision to both coordinates.
///
/// ```
/// use geom::Point;
///
/// assert_eq!(format!("{:.1}", Point::new(1.0, 2.25)), "(1.0, 2.2)");
/// ```
impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("(")?;
        fmt::Display::fmt(&self.x, f)?;
        f.write_str(", ")?;
        fmt::Display::fmt(&self.y, f)?;
        f.write_str(")")
    }
}

/// The displacement from `rhs` to `self`.
impl Sub for Point {
    type Output = Vector;

    fn sub(self, rhs: Self) -> Vector {
        Vector::new(self.x - rhs.x, self.y - rhs.y)
    }
}

/// The point reached by moving from `self` by `rhs`.
impl Add<Vector> for Point {
    type Output = Self;

    fn add(self, rhs: Vector) -> Self {
        Self::new(self.x + rhs.x(), self.y + rhs.y())
    }
}

/// The point reached by moving from `self` by the opposite of `rhs`.
impl Sub<Vector> for Point {
    type Output = Self;

    fn sub(self, rhs: Vector) -> Self {
        Self::new(self.x - rhs.x(), self.y - rhs.y())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accessors_return_constructor_arguments() {
        let p = Point::new(3.0, -4.5);
        assert!((p.x() - 3.0).abs() < f64::EPSILON);
        assert!((p.y() - -4.5).abs() < f64::EPSILON);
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
        let p = Point::new(1.0, 1.0) + Vector::new(2.0, -3.0);
        assert_eq!(p, Point::new(3.0, -2.0));
    }

    #[test]
    fn point_minus_vector_is_point() {
        let p = Point::new(1.0, 1.0) - Vector::new(2.0, -3.0);
        assert_eq!(p, Point::new(-1.0, 4.0));
    }

    #[test]
    fn adding_difference_round_trips() {
        let a = Point::new(-2.0, 8.0);
        let b = Point::new(6.0, 0.5);
        assert_eq!(a + (b - a), b);
        assert_eq!(b - (b - a), a);
    }

    #[test]
    fn display_formats_coordinates() {
        assert_eq!(Point::new(1.0, -2.5).to_string(), "(1, -2.5)");
        assert_eq!(format!("{:.2}", Point::new(1.0, 2.0)), "(1.00, 2.00)");
    }
}
