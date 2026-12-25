//! Simple polygons.

use crate::{Point, Shape, ShapeError};

/// The fewest vertices that enclose an area (a triangle).
const MIN_VERTICES: usize = 3;

/// A simple polygon given by its vertices in boundary order.
///
/// The polygon is implicitly closed: an edge runs from the last vertex back
/// to the first, so the first vertex should not be repeated at the end.
/// Vertices may be listed clockwise or counter-clockwise.
///
/// The polygon is expected to be *simple*, i.e. its edges must not cross.
/// This is not checked; for self-intersecting input, [`Polygon::area`]
/// returns the absolute signed (shoelace) area, which is not the enclosed
/// area.
///
/// # Examples
///
/// ```
/// use geom::{Point, Polygon, Shape};
///
/// let square = Polygon::new(vec![
///     Point::new(0.0, 0.0),
///     Point::new(2.0, 0.0),
///     Point::new(2.0, 2.0),
///     Point::new(0.0, 2.0),
/// ]);
/// assert_eq!(square.area(), 4.0);
/// assert_eq!(square.perimeter(), 8.0);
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
    /// Panics if `points` has fewer than 3 vertices. Use
    /// [`Polygon::try_new`] for unchecked input.
    #[must_use]
    pub fn new(points: Vec<Point>) -> Self {
        match Self::try_new(points) {
            Ok(polygon) => polygon,
            Err(err) => panic!("invalid polygon: {err}"),
        }
    }

    /// Creates a polygon from its vertices in boundary order, validating them.
    ///
    /// # Errors
    ///
    /// Returns an error for which [`ShapeError::is_too_few_vertices`] holds
    /// if `points` has fewer than 3 vertices.
    pub fn try_new(points: Vec<Point>) -> Result<Self, ShapeError> {
        if points.len() >= MIN_VERTICES {
            Ok(Self { points })
        } else {
            Err(ShapeError::too_few_vertices(points.len()))
        }
    }

    /// Returns the vertices in boundary order.
    #[must_use]
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Returns the enclosed area, computed with the shoelace formula.
    ///
    /// The result is the same regardless of vertex orientation.
    #[must_use]
    pub fn area(&self) -> f64 {
        let twice_signed: f64 = self
            .edges()
            .map(|(a, b)| a.x() * b.y() - b.x() * a.y())
            .sum();
        twice_signed.abs() / 2.0
    }

    /// Returns the total length of all edges, including the closing edge.
    #[must_use]
    pub fn perimeter(&self) -> f64 {
        self.edges().map(|(a, b)| (b - a).length()).sum()
    }

    /// Iterates over the edges as `(start, end)` pairs, closing the loop.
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
