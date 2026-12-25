//! 2D geometry.
//!
//! The crate is organized into modules by topic:
//!
//! - [`primitives`]: [`Point`] and [`Vector`] and the arithmetic between them.
//! - [`shapes`]: the [`Shape`] trait and the shapes that implement it
//!   ([`Rect`], [`Circle`], [`Polygon`]).
//!
//! Every public type is also re-exported at the crate root (e.g. `geom::Point`),
//! and [`prelude`] brings the common types and traits into scope in one line:
//!
//! ```
//! use geom::prelude::*;
//!
//! let rect = Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 3.0));
//! assert_eq!(rect.area(), 6.0);
//! ```

pub mod prelude;
pub mod primitives;
pub mod shapes;

pub use primitives::{Point, Vector};
pub use shapes::{Circle, Polygon, Rect, Shape};
