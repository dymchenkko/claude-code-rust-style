//! 2D geometry primitives and shapes.
//!
//! The crate is organized into modules by topic, but every public type is
//! re-exported from the crate root, so you never need to know where a type
//! lives to use it:
//!
//! - **Primitives**: [`Point`] (a location) and [`Vector`] (a displacement).
//! - **Shapes**: the [`Shape`] trait and its implementations [`Rect`],
//!   [`Circle`] and [`Polygon`].
//!
//! # Examples
//!
//! ```
//! use geom::{Circle, Point, Polygon, Rect, Shape, Vector};
//!
//! let origin = Point::new(0.0, 0.0);
//! let corner = origin + Vector::new(4.0, 3.0);
//! assert_eq!((corner - origin).length(), 5.0);
//!
//! let shapes: Vec<Box<dyn Shape>> = vec![
//!     Box::new(Rect::new(origin, corner)),
//!     Box::new(Circle::new(origin, 1.0)),
//!     Box::new(Polygon::new(vec![origin, Point::new(4.0, 0.0), corner])),
//! ];
//! let total_area: f64 = shapes.iter().map(|s| s.area()).sum();
//! assert!((total_area - (12.0 + std::f64::consts::PI + 6.0)).abs() < 1e-12);
//! ```

mod primitives;
mod shapes;

#[doc(inline)]
pub use primitives::{Point, Vector};
#[doc(inline)]
pub use shapes::{Circle, Polygon, Rect, Shape};
