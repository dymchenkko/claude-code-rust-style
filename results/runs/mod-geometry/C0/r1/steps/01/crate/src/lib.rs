//! 2D geometry.
//!
//! The library is organized into modules by topic:
//!
//! - [`primitives`]: basic values such as [`Point`] and [`Vector`].
//! - [`shapes`]: the [`Shape`] trait and the closed shapes that implement it.
//!
//! The most commonly used types are re-exported at the crate root, so you can
//! write `geom::Point` instead of `geom::primitives::Point`. To bring all of
//! them (and the [`Shape`] trait) into scope at once, use the prelude:
//!
//! ```
//! use geom::prelude::*;
//!
//! let square = Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 2.0));
//! assert_eq!(square.area(), 4.0);
//! ```

pub mod prelude;
pub mod primitives;
pub mod shapes;

pub use primitives::{Point, Vector};
pub use shapes::{Circle, Polygon, Rect, Shape};
