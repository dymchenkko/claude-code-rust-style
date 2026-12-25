//! The [`Polygon`] type.

use super::Shape;
use crate::primitives::Point;

/// A simple (non-self-intersecting) polygon.
///
/// The vertices are stored in boundary order, either clockwise or
/// counter-clockwise; the edge from the last vertex back to the first is
/// implied, so the first vertex should not be repeated at the end.
///
/// Simplicity is not checked. For a self-intersecting polygon, [`area`]
/// returns the absolute value of the signed shoelace area, which is not the
/// enclosed area.
///
/// [`area`]: Shape::area
///
/// # Examples
///
/// ```
/// use geom::{Point, Polygon, Shape};
///
/// let triangle = Polygon::new(vec![
///     Point::new(0.0, 0.0),
///     Point::new(4.0, 0.0),
///     Point::new(0.0, 3.0),
/// ]);
/// assert_eq!(triangle.area(), 6.0);
/// assert_eq!(triangle.perimeter(), 12.0);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon {
    points: Vec<Point>,
}

impl Polygon {
    /// Creates a polygon from its vertices, given in boundary order.
    ///
    /// # Panics
    ///
    /// Panics if `points` has fewer than 3 vertices.
    #[must_use]
    pub fn new(points: Vec<Point>) -> Self {
        assert!(
            points.len() >= 3,
            "Polygon::new: a polygon needs at least 3 vertices, got {}",
            points.len()
        );
        Self { points }
    }

    /// Returns the vertices in boundary order.
    #[must_use]
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Iterates over the edges as `(start, end)` pairs, including the
    /// closing edge from the last vertex to the first.
    fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        let next = self.points.iter().cycle().skip(1);
        self.points.iter().copied().zip(next.copied())
    }
}

impl Shape for Polygon {
    /// Returns the enclosed area, computed with the shoelace formula.
    fn area(&self) -> f64 {
        let twice_signed: f64 = self
            .edges()
            .map(|(a, b)| a.x() * b.y() - b.x() * a.y())
            .sum();
        twice_signed.abs() / 2.0
    }

    fn perimeter(&self) -> f64 {
        self.edges().map(|(a, b)| (b - a).length()).sum()
    }
}

#[cfg(test)]
#[expect(
    clippy::float_cmp,
    reason = "expected values are exactly representable"
)]
mod tests {
    use super::*;

    fn square() -> Vec<Point> {
        vec![
            Point::new(0.0, 0.0),
            Point::new(2.0, 0.0),
            Point::new(2.0, 2.0),
            Point::new(0.0, 2.0),
        ]
    }

    #[test]
    fn points_are_kept_in_order() {
        assert_eq!(Polygon::new(square()).points(), square().as_slice());
    }

    #[test]
    fn square_counter_clockwise() {
        let p = Polygon::new(square());
        assert_eq!(p.area(), 4.0);
        assert_eq!(p.perimeter(), 8.0);
    }

    #[test]
    fn square_clockwise_has_positive_area() {
        let mut points = square();
        points.reverse();
        let p = Polygon::new(points);
        assert_eq!(p.area(), 4.0);
        assert_eq!(p.perimeter(), 8.0);
    }

    #[test]
    fn concave_polygon() {
        // An L shape: a 2x2 square with the top-right 1x1 quadrant removed.
        let p = Polygon::new(vec![
            Point::new(0.0, 0.0),
            Point::new(2.0, 0.0),
            Point::new(2.0, 1.0),
            Point::new(1.0, 1.0),
            Point::new(1.0, 2.0),
            Point::new(0.0, 2.0),
        ]);
        assert_eq!(p.area(), 3.0);
        assert_eq!(p.perimeter(), 8.0);
    }

    #[test]
    fn translated_triangle() {
        let p = Polygon::new(vec![
            Point::new(10.0, 10.0),
            Point::new(14.0, 10.0),
            Point::new(10.0, 13.0),
        ]);
        assert_eq!(p.area(), 6.0);
        assert_eq!(p.perimeter(), 12.0);
    }

    #[test]
    #[should_panic(expected = "at least 3 vertices, got 2")]
    fn too_few_points_panics() {
        let _ = Polygon::new(vec![Point::new(0.0, 0.0), Point::new(1.0, 0.0)]);
    }

    #[test]
    #[should_panic(expected = "at least 3 vertices, got 0")]
    fn empty_panics() {
        let _ = Polygon::new(Vec::new());
    }
}
