//! The error returned when shape construction fails.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter};

use crate::Point;

/// The reason a shape could not be constructed.
#[derive(Debug)]
pub(crate) enum ErrorKind {
    /// A rectangle's `min` exceeds its `max` on at least one axis.
    InvertedRect { min: Point, max: Point },
    /// A circle's radius is negative or NaN.
    InvalidRadius(f64),
    /// A polygon has fewer than three vertices.
    TooFewVertices(usize),
}

impl Display for ErrorKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvertedRect { min, max } => write!(
                f,
                "rectangle min {min} must not exceed max {max} on either axis"
            ),
            Self::InvalidRadius(radius) => {
                write!(f, "circle radius must be non-negative, got {radius}")
            }
            Self::TooFewVertices(count) => {
                write!(f, "polygon needs at least 3 vertices, got {count}")
            }
        }
    }
}

/// An error returned when shape parameters violate the shape's invariants.
///
/// Returned by the `try_new` constructors of [`Rect`](crate::Rect),
/// [`Circle`](crate::Circle) and [`Polygon`](crate::Polygon). Use the
/// `is_*` methods to find out which invariant was violated.
///
/// # Examples
///
/// ```
/// use geom::{Circle, Point};
///
/// let err = Circle::try_new(Point::new(0.0, 0.0), -1.0).unwrap_err();
/// assert!(err.is_invalid_radius());
/// ```
#[derive(Debug)]
pub struct ShapeError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

impl ShapeError {
    pub(crate) fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if a rectangle's `min` corner exceeded its `max` corner.
    #[must_use]
    pub fn is_inverted_rect(&self) -> bool {
        matches!(self.kind, ErrorKind::InvertedRect { .. })
    }

    /// Returns `true` if a circle's radius was negative or NaN.
    #[must_use]
    pub fn is_invalid_radius(&self) -> bool {
        matches!(self.kind, ErrorKind::InvalidRadius(_))
    }

    /// Returns `true` if a polygon had fewer than three vertices.
    #[must_use]
    pub fn is_too_few_vertices(&self) -> bool {
        matches!(self.kind, ErrorKind::TooFewVertices(_))
    }
}

impl Display for ShapeError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "invalid shape: {}", self.kind)?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ShapeError {}
