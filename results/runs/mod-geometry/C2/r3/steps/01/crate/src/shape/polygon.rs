use crate::primitive::Point;

use super::Shape;

/// A simple polygon given by its vertices in order.
///
/// The boundary runs from each vertex to the next and closes from the last
/// vertex back to the first. Vertices may be listed clockwise or
/// counter-clockwise.
///
/// # Examples
///
/// ```
/// use geom::{Point, Polygon};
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
    /// Creates a polygon from its vertices in boundary order.
    ///
    /// The polygon is assumed to be simple (its edges do not cross); this is
    /// not checked. The closing edge is implicit, so do not repeat the first
    /// vertex at the end.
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

    /// Returns the area of the polygon, computed with the shoelace formula.
    ///
    /// The result is non-negative regardless of vertex orientation.
    #[must_use]
    pub fn area(&self) -> f64 {
        let twice_signed: f64 = self
            .edges()
            .map(|(a, b)| a.x() * b.y() - b.x() * a.y())
            .sum();
        twice_signed.abs() / 2.0
    }

    /// Returns the total length of the polygon's edges, including the
    /// closing edge.
    #[must_use]
    pub fn perimeter(&self) -> f64 {
        self.edges().map(|(a, b)| (b - a).length()).sum()
    }

    /// Iterates over the edges as `(start, end)` pairs, including the
    /// closing edge from the last vertex to the first.
    fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        let next = self.points.iter().cycle().skip(1);
        self.points.iter().copied().zip(next.copied())
    }
}

impl Shape for Polygon {
    fn area(&self) -> f64 {
        Self::area(self)
    }

    fn perimeter(&self) -> f64 {
        Self::perimeter(self)
    }
}

#[cfg(test)]
#[expect(
    clippy::float_cmp,
    reason = "test values are exactly representable, so exact comparison is intended"
)]
mod tests {
    use super::*;

    fn poly(coords: &[(f64, f64)]) -> Polygon {
        Polygon::new(coords.iter().map(|&(x, y)| Point::new(x, y)).collect())
    }

    #[test]
    fn points_are_preserved() {
        let p = poly(&[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)]);
        assert_eq!(
            p.points(),
            &[
                Point::new(0.0, 0.0),
                Point::new(1.0, 0.0),
                Point::new(0.0, 1.0)
            ]
        );
    }

    #[test]
    fn square_area_and_perimeter() {
        let p = poly(&[(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)]);
        assert_eq!(Shape::area(&p), 4.0);
        assert_eq!(Shape::perimeter(&p), 8.0);
    }

    #[test]
    fn area_ignores_orientation() {
        let ccw = poly(&[(0.0, 0.0), (4.0, 0.0), (0.0, 3.0)]);
        let cw = poly(&[(0.0, 0.0), (0.0, 3.0), (4.0, 0.0)]);
        assert_eq!(ccw.area(), 6.0);
        assert_eq!(cw.area(), 6.0);
    }

    #[test]
    fn concave_polygon_area() {
        // An L shape: 3x3 square with the top-right 2x2 removed, area 5.
        let p = poly(&[
            (0.0, 0.0),
            (3.0, 0.0),
            (3.0, 1.0),
            (1.0, 1.0),
            (1.0, 3.0),
            (0.0, 3.0),
        ]);
        assert_eq!(p.area(), 5.0);
        assert_eq!(p.perimeter(), 12.0);
    }

    #[test]
    fn translated_polygon_has_same_area() {
        let p = poly(&[(100.0, 100.0), (104.0, 100.0), (100.0, 103.0)]);
        assert_eq!(p.area(), 6.0);
        assert_eq!(p.perimeter(), 12.0);
    }

    #[test]
    fn collinear_vertices_have_zero_area() {
        let p = poly(&[(0.0, 0.0), (1.0, 1.0), (2.0, 2.0)]);
        assert_eq!(p.area(), 0.0);
    }

    #[test]
    #[should_panic(expected = "at least 3 vertices")]
    fn too_few_vertices_panics() {
        let _ = poly(&[(0.0, 0.0), (1.0, 0.0)]);
    }

    #[test]
    #[should_panic(expected = "at least 3 vertices")]
    fn empty_panics() {
        let _ = Polygon::new(Vec::new());
    }
}
