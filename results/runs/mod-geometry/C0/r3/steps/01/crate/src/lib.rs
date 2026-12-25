//! `geom`: 2D geometry.
//!
//! The crate is organized into modules by topic:
//!
//! - [`primitives`]: basic values such as [`Point`] and [`Vector`].
//! - [`shapes`]: the [`Shape`] trait and closed shapes ([`Rect`], [`Circle`], [`Polygon`]).
//!
//! Every public type is also re-exported from the crate root, so `geom::Point` and
//! `geom::primitives::Point` name the same type. To bring everything into scope at once:
//!
//! ```
//! use geom::prelude::*;
//!
//! let r = Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 3.0));
//! assert_eq!(r.area(), 6.0);
//! ```

pub mod prelude;
pub mod primitives;
pub mod shapes;

pub use primitives::{Point, Vector};
pub use shapes::{Circle, Polygon, Rect, Shape};
