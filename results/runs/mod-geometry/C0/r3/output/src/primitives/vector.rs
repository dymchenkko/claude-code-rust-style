use std::ops::{Add, Mul, Neg, Sub};

/// A displacement in the plane.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vector {
    x: f64,
    y: f64,
}

impl Vector {
    /// Creates a vector with components `(x, y)`.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// The x component.
    pub const fn x(self) -> f64 {
        self.x
    }

    /// The y component.
    pub const fn y(self) -> f64 {
        self.y
    }

    /// The dot product of `self` and `other`.
    pub fn dot(self, other: Vector) -> f64 {
        self.x * other.x + self.y * other.y
    }

    /// The Euclidean length.
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }
}

impl Add for Vector {
    type Output = Vector;

    fn add(self, rhs: Vector) -> Vector {
        Vector::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Vector {
    type Output = Vector;

    fn sub(self, rhs: Vector) -> Vector {
        Vector::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Mul<f64> for Vector {
    type Output = Vector;

    fn mul(self, rhs: f64) -> Vector {
        Vector::new(self.x * rhs, self.y * rhs)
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
    fn accessors() {
        let v = Vector::new(3.0, -4.0);
        assert_eq!(v.x(), 3.0);
        assert_eq!(v.y(), -4.0);
    }

    #[test]
    fn arithmetic() {
        let a = Vector::new(1.0, 2.0);
        let b = Vector::new(3.0, 5.0);
        assert_eq!(a + b, Vector::new(4.0, 7.0));
        assert_eq!(b - a, Vector::new(2.0, 3.0));
        assert_eq!(a * 2.5, Vector::new(2.5, 5.0));
        assert_eq!(-a, Vector::new(-1.0, -2.0));
    }

    #[test]
    fn dot_and_length() {
        let a = Vector::new(1.0, 2.0);
        let b = Vector::new(3.0, -4.0);
        assert_eq!(a.dot(b), -5.0);
        assert_eq!(Vector::new(1.0, 0.0).dot(Vector::new(0.0, 1.0)), 0.0);
        assert_eq!(b.length(), 5.0);
        assert_eq!(Vector::default().length(), 0.0);
    }
}
