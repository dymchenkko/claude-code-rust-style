use super::Shape;
use crate::Point;

/// A simple polygon.
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon {
    points: Vec<Point>,
}

impl Polygon {
    /// Creates a polygon from vertices in order.
    ///
    /// # Panics
    ///
    /// Panics if fewer than 3 points are given.
    pub fn new(points: Vec<Point>) -> Self {
        assert!(points.len() >= 3, "a polygon needs at least 3 vertices, got {}", points.len());
        Self { points }
    }

    fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.points.iter().copied().zip(self.points.iter().copied().cycle().skip(1))
    }
}

impl Shape for Polygon {
    fn area(&self) -> f64 {
        let twice: f64 = self.edges().map(|(a, b)| a.x() * b.y() - b.x() * a.y()).sum();
        twice.abs() / 2.0
    }

    fn perimeter(&self) -> f64 {
        self.edges().map(|(a, b)| (b - a).length()).sum()
    }
}
