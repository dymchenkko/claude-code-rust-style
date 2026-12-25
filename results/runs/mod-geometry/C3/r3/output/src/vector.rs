//! Displacements in the plane.

use std::fmt;
use std::ops::{Add, Mul, Neg, Sub};

/// A displacement in the 2D plane, with a direction and a length.
///
/// Vectors form a vector space: they can be added, subtracted, negated and
/// scaled by an `f64`. Adding a vector to a [`Point`](crate::Point) moves the
/// point.
///
/// # Examples
///
/// ```
/// use geom::Vector;
///
/// let v = Vector::new(3.0, 4.0);
///
/// assert_eq!(v.length(), 5.0);
/// assert_eq!(v * 2.0, Vector::new(6.0, 8.0));
/// assert_eq!(v + -v, Vector::new(0.0, 0.0));
/// assert_eq!(v.dot(Vector::new(-4.0, 3.0)), 0.0); // perpendicular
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
    ///
    /// The result is zero for perpendicular vectors, positive when they point
    /// in broadly the same direction and negative when they point apart.
    #[must_use]
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    /// Returns the Euclidean length of the vector.
    ///
    /// Computed with [`f64::hypot`], so it does not overflow or underflow for
    /// components whose squares would.
    #[must_use]
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }
}

impl fmt::Display for Vector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{}, {}>", self.x, self.y)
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

    /// Scales both components by `rhs`.
    fn mul(self, rhs: f64) -> Self {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

impl Neg for Vector {
    type Output = Self;

    /// Returns a vector of the same length pointing the opposite way.
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}
