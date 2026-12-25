use std::ops::{Add, Mul, Neg, Sub};

/// A displacement in the 2D plane, with a direction and a length.
///
/// ```
/// use geom::Vector;
///
/// let v = Vector::new(3.0, 4.0);
/// assert_eq!(v.length(), 5.0);
/// assert_eq!(v * 2.0, Vector::new(6.0, 8.0));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vector {
    x: f64,
    y: f64,
}

impl Vector {
    /// Creates a vector with components `(x, y)`.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// Returns the x component.
    pub const fn x(self) -> f64 {
        self.x
    }

    /// Returns the y component.
    pub const fn y(self) -> f64 {
        self.y
    }

    /// Returns the dot product of `self` and `other`.
    pub fn dot(self, other: Vector) -> f64 {
        self.x * other.x + self.y * other.y
    }

    /// Returns the Euclidean length of the vector.
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }
}

impl Add for Vector {
    type Output = Vector;

    fn add(self, other: Vector) -> Vector {
        Vector::new(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Vector {
    type Output = Vector;

    fn sub(self, other: Vector) -> Vector {
        Vector::new(self.x - other.x, self.y - other.y)
    }
}

impl Mul<f64> for Vector {
    type Output = Vector;

    fn mul(self, scale: f64) -> Vector {
        Vector::new(self.x * scale, self.y * scale)
    }
}

impl Neg for Vector {
    type Output = Vector;

    fn neg(self) -> Vector {
        Vector::new(-self.x, -self.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_stores_components() {
        let v = Vector::new(-3.0, 0.5);
        assert_eq!(v.x(), -3.0);
        assert_eq!(v.y(), 0.5);
    }

    #[test]
    fn add() {
        assert_eq!(
            Vector::new(1.0, 2.0) + Vector::new(3.0, -5.0),
            Vector::new(4.0, -3.0)
        );
    }

    #[test]
    fn sub() {
        assert_eq!(
            Vector::new(1.0, 2.0) - Vector::new(3.0, -5.0),
            Vector::new(-2.0, 7.0)
        );
    }

    #[test]
    fn mul_by_scalar() {
        assert_eq!(Vector::new(1.0, -2.0) * 3.0, Vector::new(3.0, -6.0));
        assert_eq!(Vector::new(1.0, -2.0) * 0.0, Vector::new(0.0, -0.0));
    }

    #[test]
    fn neg() {
        assert_eq!(-Vector::new(1.0, -2.0), Vector::new(-1.0, 2.0));
    }

    #[test]
    fn dot() {
        assert_eq!(Vector::new(1.0, 2.0).dot(Vector::new(3.0, 4.0)), 11.0);
    }

    #[test]
    fn dot_of_perpendicular_vectors_is_zero() {
        assert_eq!(Vector::new(2.0, 0.0).dot(Vector::new(0.0, 5.0)), 0.0);
    }

    #[test]
    fn length() {
        assert_eq!(Vector::new(3.0, 4.0).length(), 5.0);
        assert_eq!(Vector::new(-3.0, -4.0).length(), 5.0);
        assert_eq!(Vector::default().length(), 0.0);
    }

    #[test]
    fn length_squared_equals_self_dot() {
        let v = Vector::new(1.5, -2.5);
        assert!((v.length() * v.length() - v.dot(v)).abs() < 1e-12);
    }
}
