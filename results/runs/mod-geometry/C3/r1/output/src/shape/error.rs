//! The error returned when a shape cannot be built from its inputs.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter};

/// Reason a shape constructor rejected its input.
#[derive(Debug)]
enum Kind {
    TooFewVertices { count: usize },
    InvertedCorners,
    InvalidRadius { radius: f64 },
}

/// An error indicating that shape construction received invalid input.
///
/// Returned by the `try_new` constructors of [`Rect`](crate::Rect),
/// [`Circle`](crate::Circle) and [`Polygon`](crate::Polygon). Use the
/// `is_*` methods to find out which constraint was violated.
#[derive(Debug)]
pub struct ShapeError {
    kind: Kind,
    backtrace: Backtrace,
}

impl ShapeError {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    pub(crate) fn too_few_vertices(count: usize) -> Self {
        Self::new(Kind::TooFewVertices { count })
    }

    pub(crate) fn inverted_corners() -> Self {
        Self::new(Kind::InvertedCorners)
    }

    pub(crate) fn invalid_radius(radius: f64) -> Self {
        Self::new(Kind::InvalidRadius { radius })
    }

    /// Returns `true` if a polygon was given fewer than three vertices.
    #[must_use]
    pub fn is_too_few_vertices(&self) -> bool {
        matches!(self.kind, Kind::TooFewVertices { .. })
    }

    /// Returns `true` if a rectangle's `min` corner exceeded its `max` corner.
    #[must_use]
    pub fn is_inverted_corners(&self) -> bool {
        matches!(self.kind, Kind::InvertedCorners)
    }

    /// Returns `true` if a circle's radius was negative, infinite or NaN.
    #[must_use]
    pub fn is_invalid_radius(&self) -> bool {
        matches!(self.kind, Kind::InvalidRadius { .. })
    }
}

impl Display for ShapeError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.kind {
            Kind::TooFewVertices { count } => {
                write!(f, "polygon needs at least 3 vertices, got {count}")?;
            }
            Kind::InvertedCorners => {
                f.write_str("rectangle `min` corner must not exceed `max` in either coordinate")?;
            }
            Kind::InvalidRadius { radius } => {
                write!(
                    f,
                    "circle radius must be finite and non-negative, got {radius}"
                )?;
            }
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ShapeError {}
