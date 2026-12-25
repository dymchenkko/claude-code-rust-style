//! Simple polygons.

use super::{Shape, ShapeError};
use crate::Point;

/// Smallest number of vertices that can enclose an area.
const MIN_VERTICES: usize = 3;

/// A simple polygon given by its vertices in boundary order.
///
/// The boundary is closed implicitly: the last vertex connects back to the
/// first, so the first vertex should not be repeated at the end. Vertices
/// may be listed clockwise or counter-clockwise.
///
/// The polygon must be simple (its edges must not cross). This is not
/// checked; for self-intersecting input, [`Shape::area`] returns the
/// absolute value of the signed shoelace area, which is not the enclosed
/// area.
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
    /// Creates a polygon from its vertices in boundary order.
    ///
    /// # Panics
    ///
    /// Panics if `points` has fewer than three vertices. Use
    /// [`Polygon::try_new`] to handle this as an error.
    #[must_use]
    pub fn new(points: Vec<Point>) -> Self {
        let count = points.len();
        let Ok(polygon) = Self::try_new(points) else {
            panic!("invalid Polygon: needs at least {MIN_VERTICES} vertices, got {count}");
        };
        polygon
    }

    /// Creates a polygon from its vertices in boundary order.
    ///
    /// # Errors
    ///
    /// Returns an error for which [`ShapeError::is_too_few_vertices`] is
    /// `true` if `points` has fewer than three vertices.
    pub fn try_new(points: Vec<Point>) -> Result<Self, ShapeError> {
        if points.len() < MIN_VERTICES {
            return Err(ShapeError::too_few_vertices(points.len()));
        }
        Ok(Self { points })
    }

    /// Returns the vertices in boundary order.
    #[must_use]
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Iterates over the edges as `(start, end)` pairs, including the
    /// closing edge from the last vertex back to the first.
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
