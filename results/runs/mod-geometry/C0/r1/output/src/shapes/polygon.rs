use super::Shape;
use crate::primitives::Point;

/// A simple (non-self-intersecting) polygon, given by its vertices in order.
///
/// The vertices may be listed clockwise or counterclockwise. The polygon is
/// implicitly closed: there is an edge from the last vertex back to the first.
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon {
    points: Vec<Point>,
}

impl Polygon {
    /// Creates a polygon from its vertices in order.
    ///
    /// # Panics
    ///
    /// Panics if fewer than 3 vertices are given.
    pub fn new(points: Vec<Point>) -> Self {
        assert!(
            points.len() >= 3,
            "Polygon::new: need at least 3 vertices, got {}",
            points.len()
        );
        Self { points }
    }

    /// The vertices, in order.
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Iterates over the edges as `(start, end)` pairs, including the closing
    /// edge from the last vertex back to the first.
    fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        let next = self.points.iter().cycle().skip(1);
        self.points.iter().copied().zip(next.copied())
    }
}

impl Shape for Polygon {
    /// Computed with the shoelace formula.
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
    fn triangle() {
        let t = Polygon::new(vec![
            Point::new(0.0, 0.0),
            Point::new(4.0, 0.0),
            Point::new(0.0, 3.0),
        ]);
        assert_eq!(t.area(), 6.0);
        assert_eq!(t.perimeter(), 12.0);
    }

    #[test]
    fn square_counterclockwise() {
        let p = Polygon::new(square());
        assert_eq!(p.area(), 4.0);
        assert_eq!(p.perimeter(), 8.0);
    }

    #[test]
    fn square_clockwise_has_same_area() {
        let mut pts = square();
        pts.reverse();
        let p = Polygon::new(pts);
        assert_eq!(p.area(), 4.0);
        assert_eq!(p.perimeter(), 8.0);
    }

    #[test]
    fn concave() {
        // An L shape: a 2x2 square with the top-right 1x1 square removed.
        let l = Polygon::new(vec![
            Point::new(0.0, 0.0),
            Point::new(2.0, 0.0),
            Point::new(2.0, 1.0),
            Point::new(1.0, 1.0),
            Point::new(1.0, 2.0),
            Point::new(0.0, 2.0),
        ]);
        assert_eq!(l.area(), 3.0);
        assert_eq!(l.perimeter(), 8.0);
    }

    #[test]
    fn offset_from_origin() {
        let pts = square()
            .into_iter()
            .map(|p| Point::new(p.x() + 100.0, p.y() - 50.0))
            .collect();
        assert_eq!(Polygon::new(pts).area(), 4.0);
    }

    #[test]
    #[should_panic]
    fn too_few_points_panics() {
        Polygon::new(vec![Point::new(0.0, 0.0), Point::new(1.0, 0.0)]);
    }
}
