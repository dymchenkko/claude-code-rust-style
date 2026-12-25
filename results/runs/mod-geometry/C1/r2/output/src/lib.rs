//! 2D geometry.
//!
//! The crate is organized into modules by topic:
//!
//! - [`primitives`]: [`Point`] and [`Vector`], and the arithmetic between them.
//! - [`shapes`]: the [`Shape`] trait and the shapes that implement it ([`Rect`],
//!   [`Circle`], [`Polygon`]).
//!
//! Every public type is also re-exported from the crate root, so `geom::Point`
//! and `geom::primitives::Point` name the same type. To bring everything
//! commonly needed into scope at once, including the [`Shape`] trait, use the
//! prelude:
//!
//! ```
//! use geom::prelude::*;
//!
//! let rect = Rect::new(Point::new(0.0, 0.0), Point::new(3.0, 4.0));
//! assert_eq!(rect.area(), 12.0);
//! ```

pub mod primitives;
pub mod shapes;

#[cfg(test)]
mod test_util;

pub use primitives::{Point, Vector};
pub use shapes::{Circle, Polygon, Rect, Shape};

/// Re-exports of the most commonly used types and traits.
///
/// Intended to be glob-imported with `use geom::prelude::*;`.
pub mod prelude {
    pub use crate::primitives::{Point, Vector};
    pub use crate::shapes::{Circle, Polygon, Rect, Shape};
}
