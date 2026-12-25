//! Positions in the plane.

use std::fmt;
use std::ops::{Add, Sub};

use crate::Vector;

/// A position in the 2D plane.
///
/// Points are locations, not displacements: subtracting two points yields
/// the [`Vector`] between them, and a vector can be added to or subtracted
/// from a point to move it. Points cannot be added to each other.
///
/// # Examples
///
/// ```
/// use geom::{Point, Vector};
///
/// let a = Point::new(1.0, 2.0);
/// let b = Point::new(4.0, 6.0);
///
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

    /// Returns the vector pointing from `rhs` to `self`.
    fn sub(self, rhs: Self) -> Vector {
        Vector::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Add<Vector> for Point {
    type Output = Self;

    /// Moves the point by `rhs`.
    fn add(self, rhs: Vector) -> Self {
        Self::new(self.x + rhs.x(), self.y + rhs.y())
    }
}

impl Sub<Vector> for Point {
    type Output = Self;

    /// Moves the point by the negation of `rhs`.
    fn sub(self, rhs: Vector) -> Self {
        Self::new(self.x - rhs.x(), self.y - rhs.y())
    }
}
