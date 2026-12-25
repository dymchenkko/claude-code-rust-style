use crate::primitives::Point;
use crate::shapes::Shape;

/// A simple polygon, described by its vertices in order.
///
/// The vertices may be given in either clockwise or counterclockwise order.
/// The last vertex is implicitly connected back to the first, so the first
/// vertex should not be repeated at the end. The polygon is assumed to be
/// simple (its edges do not cross); this is not checked, and the area of a
/// self-intersecting polygon is not meaningful.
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
    /// Creates a polygon from its vertices, listed in order around the
    /// boundary.
    ///
    /// # Panics
    ///
    /// Panics if `points` has fewer than 3 vertices.
    pub fn new(points: Vec<Point>) -> Self {
        assert!(
            points.len() >= 3,
            "Polygon::new: a polygon needs at least 3 vertices, got {}",
            points.len()
        );
        Self { points }
    }

    /// Returns the vertices in the order they were given.
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Returns each edge as a `(start, end)` pair, including the closing edge
    /// from the last vertex back to the first.
    fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        let next = self.points.iter().cycle().skip(1);
        self.points.iter().copied().zip(next.copied())
    }
}

impl Shape for Polygon {
    /// Computes the area with the shoelace formula.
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
    use crate::shapes::Rect;
    use crate::test_util::assert_approx_eq;

    fn unit_square() -> Vec<Point> {
        vec![
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(1.0, 1.0),
            Point::new(0.0, 1.0),
        ]
    }

    #[test]
    fn points_preserves_order() {
        let polygon = Polygon::new(unit_square());
        assert_eq!(polygon.points(), unit_square().as_slice());
    }

    #[test]
    fn edges_include_closing_edge() {
        let polygon = Polygon::new(unit_square());
        let edges: Vec<_> = polygon.edges().collect();
        assert_eq!(edges.len(), 4);
        assert_eq!(edges[3], (Point::new(0.0, 1.0), Point::new(0.0, 0.0)));
    }

    #[test]
    fn square_area_and_perimeter() {
        let polygon = Polygon::new(unit_square());
        assert_eq!(polygon.area(), 1.0);
        assert_eq!(polygon.perimeter(), 4.0);
    }

    #[test]
    fn area_is_independent_of_orientation() {
        let mut points = unit_square();
        points.reverse();
        let polygon = Polygon::new(points);
        assert_eq!(polygon.area(), 1.0);
        assert_eq!(polygon.perimeter(), 4.0);
    }

    #[test]
    fn area_is_independent_of_translation() {
        let points = vec![
            Point::new(100.0, 200.0),
            Point::new(104.0, 200.0),
            Point::new(100.0, 203.0),
        ];
        let polygon = Polygon::new(points);
        assert_approx_eq(polygon.area(), 6.0);
        assert_approx_eq(polygon.perimeter(), 12.0);
    }

    #[test]
    fn concave_polygon() {
        // An L shape: a 2x2 square with the top-right 1x1 quadrant removed.
        let polygon = Polygon::new(vec![
            Point::new(0.0, 0.0),
            Point::new(2.0, 0.0),
            Point::new(2.0, 1.0),
            Point::new(1.0, 1.0),
            Point::new(1.0, 2.0),
            Point::new(0.0, 2.0),
        ]);
        assert_eq!(polygon.area(), 3.0);
        assert_eq!(polygon.perimeter(), 8.0);
    }

    #[test]
    fn matches_equivalent_rect() {
        let rect = Rect::new(Point::new(-1.5, 2.0), Point::new(3.0, 4.5));
        let polygon = Polygon::new(vec![
            rect.min(),
            Point::new(rect.max().x(), rect.min().y()),
            rect.max(),
            Point::new(rect.min().x(), rect.max().y()),
        ]);
        assert_approx_eq(polygon.area(), rect.area());
        assert_approx_eq(polygon.perimeter(), rect.perimeter());
    }

    #[test]
    fn collinear_vertices_have_zero_area() {
        let polygon = Polygon::new(vec![
            Point::new(0.0, 0.0),
            Point::new(1.0, 1.0),
            Point::new(2.0, 2.0),
        ]);
        assert_eq!(polygon.area(), 0.0);
    }

    #[test]
    #[should_panic(expected = "at least 3 vertices")]
    fn new_panics_with_two_points() {
        Polygon::new(vec![Point::new(0.0, 0.0), Point::new(1.0, 0.0)]);
    }

    #[test]
    #[should_panic(expected = "at least 3 vertices")]
    fn new_panics_with_no_points() {
        Polygon::new(Vec::new());
    }
}
