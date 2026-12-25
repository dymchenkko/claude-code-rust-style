//! The [`Vector`] type.

use std::fmt;
use std::ops::{Add, Mul, Neg, Sub};

/// A displacement in the 2D plane, with a direction and a length.
///
/// # Examples
///
/// ```
/// use geom::Vector;
///
/// let v = Vector::new(3.0, 4.0);
/// assert_eq!(v.length(), 5.0);
/// assert_eq!(v * 2.0, Vector::new(6.0, 8.0));
/// assert_eq!(v.dot(Vector::new(1.0, 0.0)), 3.0);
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

#[cfg(test)]
#[expect(
    clippy::float_cmp,
    reason = "expected values are exactly representable"
)]
mod tests {
    use super::*;

    #[test]
    fn accessors() {
        let v = Vector::new(-1.0, 2.5);
        assert_eq!(v.x(), -1.0);
        assert_eq!(v.y(), 2.5);
    }

    #[test]
    fn default_is_zero() {
        assert_eq!(Vector::default(), Vector::new(0.0, 0.0));
    }

    #[test]
    fn add_and_sub() {
        let a = Vector::new(1.0, 2.0);
        let b = Vector::new(3.0, -5.0);
        assert_eq!(a + b, Vector::new(4.0, -3.0));
        assert_eq!(a - b, Vector::new(-2.0, 7.0));
    }

    #[test]
    fn scale() {
        assert_eq!(Vector::new(1.0, -2.0) * 3.0, Vector::new(3.0, -6.0));
        assert_eq!(Vector::new(1.0, -2.0) * 0.0, Vector::new(0.0, -0.0));
    }

    #[test]
    fn negate() {
        assert_eq!(-Vector::new(1.0, -2.0), Vector::new(-1.0, 2.0));
    }

    #[test]
    fn dot() {
        assert_eq!(Vector::new(1.0, 2.0).dot(Vector::new(3.0, 4.0)), 11.0);
        assert_eq!(Vector::new(1.0, 0.0).dot(Vector::new(0.0, 1.0)), 0.0);
    }

    #[test]
    fn length() {
        assert_eq!(Vector::new(3.0, 4.0).length(), 5.0);
        assert_eq!(Vector::new(-3.0, -4.0).length(), 5.0);
        assert_eq!(Vector::default().length(), 0.0);
    }

    #[test]
    fn display() {
        assert_eq!(Vector::new(1.0, -2.5).to_string(), "<1, -2.5>");
    }
}
