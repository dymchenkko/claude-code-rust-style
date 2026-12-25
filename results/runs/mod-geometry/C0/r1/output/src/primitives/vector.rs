use std::ops::{Add, Mul, Neg, Sub};

/// A displacement in the plane, with a direction and a length.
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

    /// The Euclidean length of the vector.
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
    fn add_and_sub() {
        let a = Vector::new(1.0, 2.0);
        let b = Vector::new(3.0, 5.0);
        assert_eq!(a + b, Vector::new(4.0, 7.0));
        assert_eq!(b - a, Vector::new(2.0, 3.0));
    }

    #[test]
    fn scale() {
        assert_eq!(Vector::new(1.0, -2.0) * 3.0, Vector::new(3.0, -6.0));
    }

    #[test]
    fn negate() {
        assert_eq!(-Vector::new(1.0, -2.0), Vector::new(-1.0, 2.0));
    }

    #[test]
    fn dot() {
        assert_eq!(Vector::new(1.0, 2.0).dot(Vector::new(3.0, 4.0)), 11.0);
        assert_eq!(Vector::new(1.0, 0.0).dot(Vector::new(0.0, 5.0)), 0.0);
    }

    #[test]
    fn length() {
        assert_eq!(Vector::new(3.0, 4.0).length(), 5.0);
        assert_eq!(Vector::default().length(), 0.0);
    }
}
