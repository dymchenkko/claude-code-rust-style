//! 2D geometry primitives and shapes.
//!
//! `geom` provides basic building blocks for planar geometry: positions
//! ([`Point`]), displacements ([`Vector`]), and closed shapes ([`Rect`],
//! [`Circle`], [`Polygon`]) that share a common [`Shape`] trait.
//!
//! Every public type is available directly from the crate root, so a single
//! `use` line is all you need:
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
//! let total: f64 = shapes.iter().map(|s| s.area()).sum();
//! assert!((total - (12.0 + std::f64::consts::PI + 6.0)).abs() < 1e-12);
//! ```
//!
//! # Coordinate system
//!
//! Coordinates are `f64` values on a plane where `x` grows to the right and
//! `y` grows upward. Methods that depend on orientation say so explicitly.

mod primitives;
mod shapes;

#[doc(inline)]
pub use primitives::{Point, Vector};
#[doc(inline)]
pub use shapes::{Circle, Polygon, Rect, Shape};
