//! A 2D geometry library.
//!
//! `geom` provides primitive values ([`Point`], [`Vector`]) and closed shapes
//! ([`Rect`], [`Circle`], [`Polygon`]) that share the [`Shape`] trait.
//!
//! # Organization
//!
//! Types live in topic modules:
//!
//! - [`primitive`]: points and vectors, and the arithmetic between them.
//! - [`shape`]: the [`Shape`] trait and the shapes that implement it.
//!
//! Every public type is also re-exported from the crate root, so most users
//! only need `use geom::{...}`.
//!
//! # Examples
//!
//! ```
//! use geom::{Circle, Point, Rect, Shape, Vector};
//!
//! let a = Point::new(1.0, 1.0);
//! let b = a + Vector::new(3.0, 4.0);
//! assert_eq!((b - a).length(), 5.0);
//!
//! let rect = Rect::new(a, b);
//! assert_eq!(rect.area(), 12.0);
//!
//! let circle = Circle::new(a, 2.0);
//! assert!((circle.perimeter() - 4.0 * std::f64::consts::PI).abs() < 1e-12);
//! ```

pub mod primitive;
pub mod shape;

#[doc(inline)]
pub use primitive::{Point, Vector};
#[doc(inline)]
pub use shape::{Circle, Polygon, Rect, Shape};
