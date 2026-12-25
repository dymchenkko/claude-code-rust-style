use super::Shape;
use crate::primitives::Point;

/// A simple (non-self-intersecting) polygon.
///
/// Vertices are stored in order, either clockwise or counter-clockwise; the edge from the
/// last vertex back to the first is implied.
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon {
    points: Vec<Point>,
}

impl Polygon {
    /// Creates a polygon from its vertices in order.
    ///
    /// The caller is responsible for the polygon being simple; this is not checked.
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

    /// Iterates over the edges as `(start, end)` pairs, including the closing edge.
    fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        let next = self.points.iter().cycle().skip(1);
        self.points.iter().copied().zip(next.copied())
    }
}

impl Shape for Polygon {
    /// The area by the shoelace formula; independent of vertex orientation.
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

    fn pts(coords: &[(f64, f64)]) -> Vec<Point> {
        coords.iter().map(|&(x, y)| Point::new(x, y)).collect()
    }

    #[test]
    fn triangle() {
        let t = Polygon::new(pts(&[(0.0, 0.0), (4.0, 0.0), (0.0, 3.0)]));
        assert_eq!(t.area(), 6.0);
        assert_eq!(t.perimeter(), 12.0);
    }

    #[test]
    fn orientation_does_not_affect_area() {
        let ccw = pts(&[(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)]);
        let cw: Vec<Point> = ccw.iter().rev().copied().collect();
        assert_eq!(Polygon::new(ccw).area(), 4.0);
        assert_eq!(Polygon::new(cw).area(), 4.0);
    }

    #[test]
    fn concave_polygon() {
        // An L shape: a 2x2 square with the top-right 1x1 quadrant removed.
        let l = Polygon::new(pts(&[
            (0.0, 0.0),
            (2.0, 0.0),
            (2.0, 1.0),
            (1.0, 1.0),
            (1.0, 2.0),
            (0.0, 2.0),
        ]));
        assert_eq!(l.area(), 3.0);
        assert_eq!(l.perimeter(), 8.0);
    }

    #[test]
    fn translated_polygon_has_same_area() {
        let p = Polygon::new(pts(&[(10.0, 10.0), (14.0, 10.0), (10.0, 13.0)]));
        assert_eq!(p.area(), 6.0);
    }

    #[test]
    #[should_panic]
    fn too_few_points_panics() {
        Polygon::new(pts(&[(0.0, 0.0), (1.0, 0.0)]));
    }
}
