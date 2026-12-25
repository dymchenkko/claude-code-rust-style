use crate::{Point, Shape};

/// A simple polygon: a closed chain of straight edges that does not cross
/// itself.
///
/// The vertices are listed in order around the boundary, either clockwise or
/// counter-clockwise. The closing edge from the last vertex back to the first
/// is implied; do not repeat the first vertex at the end.
///
/// # Examples
///
/// ```
/// use geom::{Point, Polygon};
///
/// // A 3-4-5 right triangle.
/// let tri = Polygon::new(vec![
///     Point::new(0.0, 0.0),
///     Point::new(4.0, 0.0),
///     Point::new(0.0, 3.0),
/// ]);
/// assert_eq!(tri.area(), 6.0);
/// assert_eq!(tri.perimeter(), 12.0);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon {
    points: Vec<Point>,
}

impl Polygon {
    /// The fewest vertices a polygon can have.
    pub const MIN_VERTICES: usize = 3;

    /// Creates a polygon from its vertices, listed in boundary order.
    ///
    /// The polygon must be simple (its edges must not cross). This is not
    /// checked, because doing so costs O(n²) or more; if the edges do cross,
    /// [`area`](Self::area) returns an unspecified, meaningless value.
    ///
    /// # Panics
    ///
    /// Panics if `points` has fewer than [`Polygon::MIN_VERTICES`] (3)
    /// vertices.
    ///
    /// # Examples
    ///
    /// ```
    /// use geom::{Point, Polygon};
    ///
    /// let square = Polygon::new(vec![
    ///     Point::new(0.0, 0.0),
    ///     Point::new(1.0, 0.0),
    ///     Point::new(1.0, 1.0),
    ///     Point::new(0.0, 1.0),
    /// ]);
    /// assert_eq!(square.points().len(), 4);
    /// ```
    ///
    /// ```should_panic
    /// use geom::{Point, Polygon};
    ///
    /// let _ = Polygon::new(vec![Point::new(0.0, 0.0), Point::new(1.0, 1.0)]);
    /// ```
    #[must_use]
    pub fn new(points: Vec<Point>) -> Self {
        assert!(
            points.len() >= Self::MIN_VERTICES,
            "Polygon::new: a polygon needs at least {} vertices, got {}",
            Self::MIN_VERTICES,
            points.len()
        );
        Self { points }
    }

    /// Returns the vertices in boundary order.
    #[must_use]
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Returns the enclosed area, computed with the shoelace formula.
    ///
    /// The result is the same whichever direction the vertices wind.
    #[must_use]
    pub fn area(&self) -> f64 {
        // Shoelace formula: half the absolute sum of the cross products of
        // consecutive vertex pairs. Its sign encodes the winding direction,
        // which the absolute value discards.
        let twice_signed_area: f64 = self
            .edges()
            .map(|(a, b)| a.x() * b.y() - b.x() * a.y())
            .sum();
        twice_signed_area.abs() / 2.0
    }

    /// Returns the total length of all edges, including the closing edge.
    #[must_use]
    pub fn perimeter(&self) -> f64 {
        self.edges().map(|(a, b)| (b - a).length()).sum()
    }

    /// Iterates over each edge as `(start, end)`, ending with the closing edge
    /// from the last vertex back to the first.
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
mod tests {
    use super::*;

    fn approx_eq(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
    }

    fn poly(coords: &[(f64, f64)]) -> Polygon {
        Polygon::new(coords.iter().map(|&(x, y)| Point::new(x, y)).collect())
    }

    #[test]
    fn right_triangle() {
        let p = poly(&[(0.0, 0.0), (4.0, 0.0), (0.0, 3.0)]);
        assert!(approx_eq(p.area(), 6.0));
        assert!(approx_eq(p.perimeter(), 12.0));
    }

    #[test]
    fn unit_square() {
        let p = poly(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]);
        assert!(approx_eq(p.area(), 1.0));
        assert!(approx_eq(p.perimeter(), 4.0));
    }

    #[test]
    fn area_is_independent_of_winding() {
        let ccw = poly(&[(0.0, 0.0), (5.0, 0.0), (5.0, 2.0), (0.0, 2.0)]);
        let cw = poly(&[(0.0, 2.0), (5.0, 2.0), (5.0, 0.0), (0.0, 0.0)]);
        assert!(approx_eq(ccw.area(), 10.0));
        assert!(approx_eq(cw.area(), 10.0));
        assert!(approx_eq(ccw.perimeter(), cw.perimeter()));
    }

    #[test]
    fn area_is_independent_of_translation() {
        let here = poly(&[(0.0, 0.0), (3.0, 0.0), (3.0, 3.0)]);
        let there = poly(&[(100.0, -50.0), (103.0, -50.0), (103.0, -47.0)]);
        assert!(approx_eq(here.area(), there.area()));
    }

    #[test]
    fn concave_polygon() {
        // An L shape: a 2x2 square with the top-right 1x1 quadrant removed.
        let p = poly(&[
            (0.0, 0.0),
            (2.0, 0.0),
            (2.0, 1.0),
            (1.0, 1.0),
            (1.0, 2.0),
            (0.0, 2.0),
        ]);
        assert!(approx_eq(p.area(), 3.0));
        assert!(approx_eq(p.perimeter(), 8.0));
    }

    #[test]
    fn collinear_vertices_have_zero_area() {
        let p = poly(&[(0.0, 0.0), (1.0, 1.0), (2.0, 2.0)]);
        assert!(approx_eq(p.area(), 0.0));
    }

    #[test]
    fn trait_matches_inherent() {
        let p = poly(&[(0.0, 0.0), (2.0, 0.0), (1.0, 2.0)]);
        let s: &dyn Shape = &p;
        assert!(approx_eq(s.area(), p.area()));
        assert!(approx_eq(s.perimeter(), p.perimeter()));
    }

    #[test]
    fn points_preserves_order() {
        let pts = vec![
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(0.0, 1.0),
        ];
        assert_eq!(Polygon::new(pts.clone()).points(), pts.as_slice());
    }

    #[test]
    #[should_panic(expected = "at least 3 vertices, got 2")]
    fn too_few_vertices_panics() {
        let _ = poly(&[(0.0, 0.0), (1.0, 1.0)]);
    }

    #[test]
    #[should_panic(expected = "at least 3 vertices, got 0")]
    fn empty_panics() {
        let _ = Polygon::new(Vec::new());
    }
}
