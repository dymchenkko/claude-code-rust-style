use crate::primitive::Point;
use crate::shape::Shape;

/// A simple (non-self-intersecting) polygon.
///
/// The vertices are stored in order, and the boundary closes automatically
/// from the last vertex back to the first. Either winding direction is
/// accepted.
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
    /// The caller is responsible for ensuring that the polygon is simple;
    /// for self-intersecting input, [`Shape::area`] does not return a
    /// meaningful value.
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

    /// Returns the vertices in order.
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Returns an iterator over the edges as `(start, end)` pairs, including
    /// the closing edge from the last vertex back to the first.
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

    fn unit_square() -> Vec<Point> {
        vec![
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(1.0, 1.0),
            Point::new(0.0, 1.0),
        ]
    }

    #[test]
    fn points_returns_vertices_in_order() {
        let polygon = Polygon::new(unit_square());
        assert_eq!(polygon.points(), unit_square().as_slice());
    }

    #[test]
    fn square() {
        let polygon = Polygon::new(unit_square());
        assert_eq!(polygon.area(), 1.0);
        assert_eq!(polygon.perimeter(), 4.0);
    }

    #[test]
    fn area_is_independent_of_winding() {
        let mut clockwise = unit_square();
        clockwise.reverse();
        let polygon = Polygon::new(clockwise);
        assert_eq!(polygon.area(), 1.0);
        assert_eq!(polygon.perimeter(), 4.0);
    }

    #[test]
    fn right_triangle() {
        let polygon = Polygon::new(vec![
            Point::new(1.0, 1.0),
            Point::new(5.0, 1.0),
            Point::new(1.0, 4.0),
        ]);
        assert_eq!(polygon.area(), 6.0);
        assert_eq!(polygon.perimeter(), 12.0);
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
    fn collinear_vertices_have_zero_area() {
        let polygon = Polygon::new(vec![
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(2.0, 0.0),
        ]);
        assert_eq!(polygon.area(), 0.0);
        assert_eq!(polygon.perimeter(), 4.0);
    }

    #[test]
    #[should_panic(expected = "at least 3 vertices")]
    fn new_panics_with_too_few_vertices() {
        Polygon::new(vec![Point::new(0.0, 0.0), Point::new(1.0, 0.0)]);
    }
}
