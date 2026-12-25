//! Points, vectors, and the arithmetic between them.

use std::fmt::{self, Display, Formatter};
use std::ops::{Add, Mul, Neg, Sub};

/// A location in the 2D plane.
///
/// Points support affine arithmetic only: `Point - Point` gives the
/// [`Vector`] between them, and a `Vector` can be added to or subtracted
/// from a `Point`. Adding two points is deliberately not supported.
///
/// # Examples
///
/// ```
/// use geom::{Point, Vector};
///
/// let p = Point::new(1.0, 2.0);
/// assert_eq!(p.x(), 1.0);
/// assert_eq!(p + Vector::new(1.0, 1.0), Point::new(2.0, 3.0));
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

/// A displacement in the 2D plane, with a direction and a length.
///
/// # Examples
///
/// ```
/// use geom::Vector;
///
/// let v = Vector::new(3.0, 4.0);
/// assert_eq!(v.length(), 5.0);
/// assert_eq!(v.dot(Vector::new(-4.0, 3.0)), 0.0);
/// assert_eq!(-v * 2.0, Vector::new(-6.0, -8.0));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vector {
    x: f64,
    y: f64,
}

impl Vector {
    /// Creates a vector with components `(x, y)`.
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// Returns the x component.
    #[must_use]
    pub const fn x(self) -> f64 {
        self.x
    }

    /// Returns the y component.
    #[must_use]
    pub const fn y(self) -> f64 {
        self.y
    }

    /// Returns the dot product of `self` and `other`.
    #[must_use]
    pub fn dot(self, other: Self) -> f64 {
        self.x.mul_add(other.x, self.y * other.y)
    }

    /// Returns the Euclidean length of the vector.
    ///
    /// Uses [`f64::hypot`], which avoids intermediate overflow and underflow.
    #[must_use]
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }
}

/// Writes `(x, y)`, forwarding format options such as precision to both
/// coordinates.
fn fmt_pair(x: f64, y: f64, f: &mut Formatter<'_>) -> fmt::Result {
    f.write_str("(")?;
    Display::fmt(&x, f)?;
    f.write_str(", ")?;
    Display::fmt(&y, f)?;
    f.write_str(")")
}

impl Display for Point {
    /// Formats the point as `(x, y)`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        fmt_pair(self.x, self.y, f)
    }
}

impl Display for Vector {
    /// Formats the vector as `(x, y)`.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        fmt_pair(self.x, self.y, f)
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
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub<Vector> for Point {
    type Output = Self;

    fn sub(self, rhs: Vector) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Add for Vector {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Vector {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Mul<f64> for Vector {
    type Output = Self;

    fn mul(self, rhs: f64) -> Self {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

impl Neg for Vector {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}
