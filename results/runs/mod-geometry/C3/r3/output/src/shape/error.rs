//! Errors raised when constructing shapes from invalid input.

use std::backtrace::Backtrace;
use std::fmt;

#[derive(Debug)]
enum ErrorKind {
    InvertedBounds,
    InvalidRadius,
    TooFewVertices { count: usize },
}

/// Returned when a shape cannot be built from the given input.
///
/// Produced by the `try_new` constructors of [`Rect`](crate::Rect),
/// [`Circle`](crate::Circle) and [`Polygon`](crate::Polygon). Use the `is_*`
/// methods to find out which requirement was violated.
///
/// # Examples
///
/// ```
/// use geom::{Point, Polygon};
///
/// let err = Polygon::try_new(vec![Point::new(0.0, 0.0)]).unwrap_err();
/// assert!(err.is_too_few_vertices());
/// ```
#[derive(Debug)]
pub struct ShapeError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

impl ShapeError {
    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    pub(crate) fn inverted_bounds() -> Self {
        Self::new(ErrorKind::InvertedBounds)
    }

    pub(crate) fn invalid_radius() -> Self {
        Self::new(ErrorKind::InvalidRadius)
    }

    pub(crate) fn too_few_vertices(count: usize) -> Self {
        Self::new(ErrorKind::TooFewVertices { count })
    }

    /// Returns `true` if a rectangle's `min` corner exceeds its `max` corner.
    #[must_use]
    pub fn is_inverted_bounds(&self) -> bool {
        matches!(self.kind, ErrorKind::InvertedBounds)
    }

    /// Returns `true` if a circle's radius was negative or not finite.
    #[must_use]
    pub fn is_invalid_radius(&self) -> bool {
        matches!(self.kind, ErrorKind::InvalidRadius)
    }

    /// Returns `true` if a polygon had fewer than three vertices.
    #[must_use]
    pub fn is_too_few_vertices(&self) -> bool {
        matches!(self.kind, ErrorKind::TooFewVertices { .. })
    }
}

impl fmt::Display for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            ErrorKind::InvertedBounds => {
                f.write_str("rectangle `min` corner must not exceed `max` corner")?;
            }
            ErrorKind::InvalidRadius => {
                f.write_str("circle radius must be finite and non-negative")?;
            }
            ErrorKind::TooFewVertices { count } => {
                write!(f, "polygon needs at least 3 vertices, got {count}")?;
            }
        }
        if let std::backtrace::BacktraceStatus::Captured = self.backtrace.status() {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ShapeError {}
