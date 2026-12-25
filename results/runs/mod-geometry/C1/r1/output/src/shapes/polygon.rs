//! The [`Polygon`] type.

use crate::primitives::Point;
use crate::shapes::Shape;

/// A simple (non-self-intersecting) polygon.
///
/// Vertices are stored in order, either clockwise or counterclockwise; the
/// last vertex is implicitly connected back to the first.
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
#[derive(Clone, Debug, PartialEq)]
pub struct Polygon {
    points: Vec<Point>,
}

impl Polygon {
    /// Creates a polygon from its vertices, given in order.
    ///
    /// The caller is responsible for ensuring the polygon is simple; this is
    /// not checked.
    ///
    /// # Panics
    ///
    /// Panics if fewer than 3 vertices are given.
    pub fn new(points: Vec<Point>) -> Self {
        assert!(
            points.len() >= 3,
            "Polygon requires at least 3 vertices, got {}",
            points.len()
        );
        Self { points }
    }

    /// Returns the vertices in order.
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Returns an iterator over the edges as `(start, end)` vertex pairs,
    /// including the closing edge from the last vertex to the first.
    fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.points
            .iter()
            .copied()
            .zip(self.points.iter().copied().cycle().skip(1))
    }
}

impl Shape for Polygon {
    /// Returns the area computed with the shoelace formula.
    ///
    /// The result is non-negative regardless of vertex winding order.
    fn area(&self) -> f64 {
        let twice_signed_area: f64 = self
            .edges()
            .map(|(a, b)| a.x() * b.y() - b.x() * a.y())
            .sum();
        twice_signed_area.abs() / 2.0
    }

    fn perimeter(&self) -> f64 {
        self.edges().map(|(a, b)| (b - a).length()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_square_ccw() -> Vec<Point> {
        vec![
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(1.0, 1.0),
            Point::new(0.0, 1.0),
        ]
    }

    #[test]
    fn points_returns_vertices_in_order() {
        let points = unit_square_ccw();
        assert_eq!(Polygon::new(points.clone()).points(), points.as_slice());
    }

    #[test]
    fn square_area_and_perimeter() {
        let square = Polygon::new(unit_square_ccw());
        assert_eq!(square.area(), 1.0);
        assert_eq!(square.perimeter(), 4.0);
    }

    #[test]
    fn area_is_independent_of_winding_order() {
        let mut points = unit_square_ccw();
        points.reverse();
        assert_eq!(Polygon::new(points).area(), 1.0);
    }

    #[test]
    fn concave_polygon_area() {
        // An L shape: a 2x2 square with the top-right 1x1 square removed.
        let l_shape = Polygon::new(vec![
            Point::new(0.0, 0.0),
            Point::new(2.0, 0.0),
            Point::new(2.0, 1.0),
            Point::new(1.0, 1.0),
            Point::new(1.0, 2.0),
            Point::new(0.0, 2.0),
        ]);
        assert_eq!(l_shape.area(), 3.0);
        assert_eq!(l_shape.perimeter(), 8.0);
    }

    #[test]
    fn translated_polygon_has_same_area() {
        let triangle = Polygon::new(vec![
            Point::new(10.0, 10.0),
            Point::new(14.0, 10.0),
            Point::new(10.0, 13.0),
        ]);
        assert_eq!(triangle.area(), 6.0);
        assert_eq!(triangle.perimeter(), 12.0);
    }

    #[test]
    #[should_panic(expected = "at least 3 vertices")]
    fn new_panics_with_too_few_vertices() {
        Polygon::new(vec![Point::new(0.0, 0.0), Point::new(1.0, 0.0)]);
    }
}
