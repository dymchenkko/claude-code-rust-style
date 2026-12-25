use std::fmt;
use std::ops::{Add, Mul, Neg, Sub};

/// A displacement in the 2D plane.
///
/// # Examples
///
/// ```
/// use geom::Vector;
///
/// let v = Vector::new(3.0, 4.0);
/// assert_eq!(v.length(), 5.0);
/// assert_eq!(v * 2.0, Vector::new(6.0, 8.0));
/// assert_eq!(-v, Vector::new(-3.0, -4.0));
/// assert_eq!(v.dot(Vector::new(1.0, 0.0)), 3.0);
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq)]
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
        self.x * other.x + self.y * other.y
    }

    /// Returns the Euclidean length of the vector.
    ///
    /// Uses [`f64::hypot`], so it does not overflow or underflow for large or
    /// tiny components.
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

/// Scales the vector by `rhs`.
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
    reason = "test values are exactly representable, so exact comparison is intended"
)]
mod tests {
    use super::*;

    #[test]
    fn accessors_return_components() {
        let v = Vector::new(-1.0, 2.5);
        assert_eq!(v.x(), -1.0);
        assert_eq!(v.y(), 2.5);
    }

    #[test]
    fn add_and_sub() {
        let a = Vector::new(1.0, 2.0);
        let b = Vector::new(3.0, -5.0);
        assert_eq!(a + b, Vector::new(4.0, -3.0));
        assert_eq!(a - b, Vector::new(-2.0, 7.0));
    }

    #[test]
    fn scale_by_scalar() {
        assert_eq!(Vector::new(1.5, -2.0) * 2.0, Vector::new(3.0, -4.0));
        assert_eq!(Vector::new(1.5, -2.0) * 0.0, Vector::new(0.0, -0.0));
    }

    #[test]
    fn negate() {
        assert_eq!(-Vector::new(1.0, -2.0), Vector::new(-1.0, 2.0));
    }

    #[test]
    fn dot_product() {
        assert_eq!(Vector::new(1.0, 2.0).dot(Vector::new(3.0, 4.0)), 11.0);
        assert_eq!(Vector::new(1.0, 0.0).dot(Vector::new(0.0, 1.0)), 0.0);
    }

    #[test]
    fn length() {
        assert_eq!(Vector::new(3.0, 4.0).length(), 5.0);
        assert_eq!(Vector::new(0.0, 0.0).length(), 0.0);
        assert_eq!(Vector::new(-6.0, 8.0).length(), 10.0);
    }

    #[test]
    fn length_does_not_overflow() {
        let v = Vector::new(1e200, 1e200);
        assert!(v.length().is_finite());
    }

    #[test]
    fn display_formats_as_angle_pair() {
        assert_eq!(Vector::new(3.0, -4.0).to_string(), "<3, -4>");
    }
}
