use super::Shape;
use crate::primitives::Point;

/// A simple (non-self-intersecting) polygon.
///
/// Vertices are stored in boundary order; the edge from the last vertex back
/// to the first is implied. Either winding direction is accepted.
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon {
    points: Vec<Point>,
}

impl Polygon {
    /// Creates a polygon from its vertices in boundary order.
    ///
    /// The polygon is assumed to be simple; this is not checked.
    ///
    /// # Panics
    ///
    /// Panics if fewer than 3 vertices are given.
    pub fn new(points: Vec<Point>) -> Self {
        assert!(
            points.len() >= 3,
            "Polygon::new: a polygon needs at least 3 vertices, got {}",
            points.len()
        );
        Self { points }
    }

    /// The vertices in boundary order.
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Iterates over the edges as `(start, end)` pairs, including the closing edge.
    fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.points
            .iter()
            .copied()
            .zip(self.points.iter().copied().cycle().skip(1))
    }
}

impl Shape for Polygon {
    /// Area by the shoelace formula; independent of winding direction.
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

    const EPS: f64 = 1e-12;

    fn pts(coords: &[(f64, f64)]) -> Vec<Point> {
        coords.iter().map(|&(x, y)| Point::new(x, y)).collect()
    }

    #[test]
    fn right_triangle() {
        let t = Polygon::new(pts(&[(0.0, 0.0), (3.0, 0.0), (0.0, 4.0)]));
        assert_eq!(t.area(), 6.0);
        assert_eq!(t.perimeter(), 12.0);
    }

    #[test]
    fn winding_does_not_affect_area() {
        let ccw = pts(&[(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)]);
        let cw: Vec<Point> = ccw.iter().rev().copied().collect();
        assert_eq!(Polygon::new(ccw).area(), 4.0);
        assert_eq!(Polygon::new(cw).area(), 4.0);
    }

    #[test]
    fn concave_polygon() {
        // An L shape: a 2x2 square with the top-right 1x1 square removed.
        let l = Polygon::new(pts(&[
            (0.0, 0.0),
            (2.0, 0.0),
            (2.0, 1.0),
            (1.0, 1.0),
            (1.0, 2.0),
            (0.0, 2.0),
        ]));
        assert!((l.area() - 3.0).abs() < EPS);
        assert!((l.perimeter() - 8.0).abs() < EPS);
    }

    #[test]
    fn offset_from_origin() {
        let sq = Polygon::new(pts(&[
            (10.0, 10.0),
            (11.0, 10.0),
            (11.0, 11.0),
            (10.0, 11.0),
        ]));
        assert!((sq.area() - 1.0).abs() < EPS);
        assert!((sq.perimeter() - 4.0).abs() < EPS);
    }

    #[test]
    fn points_accessor() {
        let v = pts(&[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)]);
        assert_eq!(Polygon::new(v.clone()).points(), v.as_slice());
    }

    #[test]
    #[should_panic(expected = "at least 3 vertices")]
    fn rejects_too_few_points() {
        Polygon::new(pts(&[(0.0, 0.0), (1.0, 1.0)]));
    }
}
