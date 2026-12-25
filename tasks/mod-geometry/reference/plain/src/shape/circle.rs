use std::f64::consts::PI;

use super::Shape;
use crate::Point;

/// A circle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    center: Point,
    radius: f64,
}

impl Circle {
    /// Creates a circle.
    pub fn new(center: Point, radius: f64) -> Self {
        Self { center, radius }
    }

    /// The center.
    pub fn center(&self) -> Point {
        self.center
    }
}

impl Shape for Circle {
    fn area(&self) -> f64 {
        PI * self.radius * self.radius
    }

    fn perimeter(&self) -> f64 {
        2.0 * PI * self.radius
    }
}
