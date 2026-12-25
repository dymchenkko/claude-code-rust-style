//! Simple polygons.

use super::Shape;
use super::error::{ErrorKind, ShapeError};
use crate::Point;

/// The fewest vertices that enclose an area.
const MIN_VERTICES: usize = 3;

/// A simple polygon given by its vertices in boundary order.
///
/// The vertices may be listed clockwise or counter-clockwise, and the
/// closing edge from the last vertex back to the first is implied. The
/// polygon must be simple, i.e. its edges must not cross each other. This is
/// not checked; for self-intersecting input, `area` and `perimeter` return
/// unspecified values.
///
/// # Examples
///
/// ```
/// use geom::{Point, Polygon};
///
/// let triangle = Polygon::new(vec![
///     Point::new(0.0, 0.0),
///     Point::new(3.0, 0.0),
///     Point::new(0.0, 4.0),
/// ]);
/// assert_eq!(triangle.area(), 6.0);
/// assert_eq!(triangle.perimeter(), 12.0);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon {
    vertices: Box<[Point]>,
}

impl Polygon {
    /// Creates a polygon from its vertices in boundary order.
    ///
    /// # Panics
    ///
    /// Panics if `points` has fewer than three vertices. Use
    /// [`Polygon::try_new`] to handle this case without panicking.
    #[must_use]
    pub fn new(points: Vec<Point>) -> Self {
        match validate(points) {
            Ok(polygon) => polygon,
            Err(kind) => panic!("{kind}"),
        }
    }

    /// Creates a polygon from its vertices, if there are at least three.
    ///
    /// # Errors
    ///
    /// Returns an error for which [`ShapeError::is_too_few_vertices`] is
    /// `true` if `points` has fewer than three vertices.
    pub fn try_new(points: Vec<Point>) -> Result<Self, ShapeError> {
        validate(points).map_err(ShapeError::new)
    }

    /// Returns the vertices in boundary order.
    #[must_use]
    pub fn vertices(&self) -> &[Point] {
        &self.vertices
    }

    /// Returns the area of the polygon, computed with the shoelace formula.
    ///
    /// The result is non-negative regardless of vertex orientation.
    #[must_use]
    pub fn area(&self) -> f64 {
        let twice_signed: f64 = self
            .edges()
            .map(|(a, b)| a.x().mul_add(b.y(), -(b.x() * a.y())))
            .sum();
        twice_signed.abs() / 2.0
    }

    /// Returns the total length of all edges, including the closing edge.
    #[must_use]
    pub fn perimeter(&self) -> f64 {
        self.edges().map(|(a, b)| (b - a).length()).sum()
    }

    /// Iterates over all edges as `(start, end)` pairs, ending with the
    /// closing edge from the last vertex to the first.
    fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        let next = self.vertices.iter().cycle().skip(1);
        self.vertices.iter().copied().zip(next.copied())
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

fn validate(points: Vec<Point>) -> Result<Polygon, ErrorKind> {
    if points.len() >= MIN_VERTICES {
        Ok(Polygon {
            vertices: points.into_boxed_slice(),
        })
    } else {
        Err(ErrorKind::TooFewVertices(points.len()))
    }
}
