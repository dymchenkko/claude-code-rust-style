use std::fmt;
use std::ops::{Add, Mul, Neg, Sub};

/// A displacement in the 2D plane, with a direction and a length.
///
/// Vectors form a vector space: they can be added, subtracted, negated, and
/// scaled by an `f64`. Use [`Point`](crate::Point) for positions.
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
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vector {
    x: f64,
    y: f64,
}

impl Vector {
    /// Creates a vector with components `(x, y)`.
    ///
    /// # Examples
    ///
    /// ```
    /// use geom::Vector;
    ///
    /// let v = Vector::new(1.0, -1.0);
    /// assert_eq!(v.x(), 1.0);
    /// assert_eq!(v.y(), -1.0);
    /// ```
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// Returns the horizontal component.
    #[must_use]
    pub const fn x(self) -> f64 {
        self.x
    }

    /// Returns the vertical component.
    #[must_use]
    pub const fn y(self) -> f64 {
        self.y
    }

    /// Returns the dot (scalar) product of `self` and `other`.
    ///
    /// The result is zero for perpendicular vectors, positive when they point
    /// in broadly the same direction, and negative when they point apart.
    ///
    /// # Examples
    ///
    /// ```
    /// use geom::Vector;
    ///
    /// let a = Vector::new(1.0, 2.0);
    /// let b = Vector::new(3.0, 4.0);
    /// assert_eq!(a.dot(b), 11.0);
    /// assert_eq!(Vector::new(1.0, 0.0).dot(Vector::new(0.0, 1.0)), 0.0);
    /// ```
    #[must_use]
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    /// Returns the Euclidean length (magnitude) of the vector.
    ///
    /// The computation avoids intermediate overflow and underflow, so it is
    /// accurate even for very large or very small components.
    ///
    /// # Examples
    ///
    /// ```
    /// use geom::Vector;
    ///
    /// assert_eq!(Vector::new(3.0, 4.0).length(), 5.0);
    /// assert!(Vector::new(1e300, 1e300).length().is_finite());
    /// ```
    #[must_use]
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }
}

/// Formats the vector as `<x, y>`, applying any precision to both components.
///
/// ```
/// use geom::Vector;
///
/// assert_eq!(format!("{:.1}", Vector::new(1.0, 2.25)), "<1.0, 2.2>");
/// ```
impl fmt::Display for Vector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<")?;
        fmt::Display::fmt(&self.x, f)?;
        f.write_str(", ")?;
        fmt::Display::fmt(&self.y, f)?;
        f.write_str(">")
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

/// Scales both components by `rhs`.
impl Mul<f64> for Vector {
    type Output = Self;

    fn mul(self, rhs: f64) -> Self {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

/// Scales both components of `rhs` by `self`, so `k * v == v * k`.
impl Mul<Vector> for f64 {
    type Output = Vector;

    fn mul(self, rhs: Vector) -> Vector {
        rhs * self
    }
}

impl Neg for Vector {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
    }

    #[test]
    fn accessors_return_constructor_arguments() {
        let v = Vector::new(-1.25, 9.0);
        assert!(approx_eq(v.x(), -1.25));
        assert!(approx_eq(v.y(), 9.0));
    }

    #[test]
    fn add_and_sub() {
        let a = Vector::new(1.0, 2.0);
        let b = Vector::new(10.0, -20.0);
        assert_eq!(a + b, Vector::new(11.0, -18.0));
        assert_eq!(a - b, Vector::new(-9.0, 22.0));
        assert_eq!(a + b - b, a);
    }

    #[test]
    fn scaling_is_commutative() {
        let v = Vector::new(1.5, -2.0);
        assert_eq!(v * 2.0, Vector::new(3.0, -4.0));
        assert_eq!(2.0 * v, v * 2.0);
        assert_eq!(v * 0.0, Vector::new(0.0, -0.0));
    }

    #[test]
    fn negation() {
        let v = Vector::new(1.0, -2.0);
        assert_eq!(-v, Vector::new(-1.0, 2.0));
        assert_eq!(-(-v), v);
        assert_eq!(v + -v, Vector::default());
    }

    #[test]
    fn dot_product() {
        assert!(approx_eq(
            Vector::new(1.0, 2.0).dot(Vector::new(3.0, 4.0)),
            11.0
        ));
        assert!(approx_eq(
            Vector::new(2.0, 0.0).dot(Vector::new(0.0, 5.0)),
            0.0
        ));
        assert!(approx_eq(
            Vector::new(1.0, 1.0).dot(Vector::new(-1.0, -1.0)),
            -2.0
        ));
    }

    #[test]
    fn dot_with_self_is_length_squared() {
        let v = Vector::new(-3.0, 7.0);
        assert!(approx_eq(v.dot(v), v.length() * v.length()));
    }

    #[test]
    fn length() {
        assert!(approx_eq(Vector::new(3.0, 4.0).length(), 5.0));
        assert!(approx_eq(Vector::new(-5.0, 12.0).length(), 13.0));
        assert!(approx_eq(Vector::default().length(), 0.0));
    }

    #[test]
    fn length_does_not_overflow() {
        let v = Vector::new(1e300, 1e300);
        assert!(v.length().is_finite());
        assert!(approx_eq(v.length(), 1e300 * 2f64.sqrt()));
    }

    #[test]
    fn display_formats_components() {
        assert_eq!(Vector::new(3.0, -0.5).to_string(), "<3, -0.5>");
    }
}
