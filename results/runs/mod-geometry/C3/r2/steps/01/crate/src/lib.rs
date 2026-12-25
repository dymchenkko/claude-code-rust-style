//! 2D geometry primitives and shapes.
//!
//! All public types are exported from the crate root, so a single `use`
//! line brings in everything you need:
//!
//! ```
//! use geom::{Circle, Point, Polygon, Rect, Shape, Vector};
//! ```
//!
//! # Primitives
//!
//! [`Point`] is a location in the plane and [`Vector`] is a displacement
//! between two locations. The arithmetic operators keep the two apart:
//! subtracting two points yields a vector, and adding a vector to a point
//! yields a point, but two points cannot be added.
//!
//! ```
//! use geom::{Point, Vector};
//!
//! let a = Point::new(1.0, 1.0);
//! let b = Point::new(4.0, 5.0);
//! let d: Vector = b - a;
//! assert_eq!(d.length(), 5.0);
//! assert_eq!(a + d, b);
//! ```
//!
//! # Shapes
//!
//! Closed shapes implement the [`Shape`] trait, which provides
//! [`area`](Shape::area) and [`perimeter`](Shape::perimeter). The same
//! methods are also available inherently on each shape, so the trait only
//! needs to be imported for generic code.
//!
//! ```
//! use geom::{Circle, Point, Polygon, Rect, Shape};
//!
//! fn total_area(shapes: &[&dyn Shape]) -> f64 {
//!     shapes.iter().map(|s| s.area()).sum()
//! }
//!
//! let rect = Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 3.0));
//! let circle = Circle::new(Point::new(0.0, 0.0), 1.0);
//! let triangle = Polygon::new(vec![
//!     Point::new(0.0, 0.0),
//!     Point::new(4.0, 0.0),
//!     Point::new(0.0, 3.0),
//! ]);
//! let total = total_area(&[&rect, &circle, &triangle]);
//! assert!((total - (6.0 + std::f64::consts::PI + 6.0)).abs() < 1e-12);
//! ```
//!
//! Shape constructors validate their input. The `new` constructors panic on
//! invalid input, while `try_new` returns a [`ShapeError`] instead.
//!
//! # Floating point
//!
//! Coordinates are `f64`. Comparisons via `PartialEq` are exact, so compare
//! computed values against a tolerance where rounding can occur.

mod primitives;
mod shapes;

#[doc(inline)]
pub use primitives::{Point, Vector};
#[doc(inline)]
pub use shapes::{Circle, Polygon, Rect, Shape, ShapeError};
