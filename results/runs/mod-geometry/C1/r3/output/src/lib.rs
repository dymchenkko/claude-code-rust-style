//! 2D geometry.
//!
//! The crate is organized into modules by topic:
//!
//! - [`primitive`]: the basic building blocks, [`Point`] and [`Vector`].
//! - [`shape`]: the [`Shape`] trait and the shapes that implement it,
//!   [`Rect`], [`Circle`], and [`Polygon`].
//!
//! Every public type is also re-exported from the crate root, so both
//! `geom::Point` and `geom::primitive::Point` work. To bring all common
//! types and traits into scope at once, use the [`prelude`]:
//!
//! ```
//! use geom::prelude::*;
//!
//! let square = Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 2.0));
//! assert_eq!(square.area(), 4.0);
//! ```

pub mod prelude;
pub mod primitive;
pub mod shape;

pub use primitive::{Point, Vector};
pub use shape::{Circle, Polygon, Rect, Shape};
