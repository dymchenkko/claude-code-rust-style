//! 2D geometry.
//!
//! The crate is organized into modules by topic:
//!
//! - [`primitives`]: [`Point`] and [`Vector`].
//! - [`shapes`]: the [`Shape`] trait and the shapes implementing it, such as
//!   [`Rect`], [`Circle`], and [`Polygon`].
//!
//! Every public type is also re-exported from the crate root, so
//! `geom::Point` and `geom::primitives::Point` name the same type. To bring
//! the commonly used types and traits into scope at once, use the
//! [`prelude`]:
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
