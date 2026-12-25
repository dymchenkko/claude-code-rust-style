//! 2D geometry primitives and shapes.
//!
//! All coordinates are `f64` in a Cartesian plane where `x` grows to the
//! right and `y` grows upward. Every public type lives at the crate root, so
//! a single `use geom::{Point, Rect, Shape};` brings in whatever you need.
//!
//! # Primitives
//!
//! - [`Point`] is a location in the plane.
//! - [`Vector`] is a displacement between two points.
//!
//! The arithmetic operators follow the usual affine rules: subtracting two
//! points yields a vector, and adding or subtracting a vector to or from a
//! point yields a point. Vectors support addition, subtraction, negation and
//! scaling by an `f64`. Adding two points is deliberately not defined.
//!
//! # Shapes
//!
//! The [`Shape`] trait exposes [`area`](Shape::area) and
//! [`perimeter`](Shape::perimeter), and is implemented by [`Rect`],
//! [`Circle`] and [`Polygon`].
//!
//! Each shape has a panicking `new` constructor for inputs known to be valid,
//! and a fallible `try_new` that returns a [`ShapeError`] for input that is
//! not (for example a polygon with fewer than three vertices).
//!
//! # Examples
//!
//! ```
//! use geom::{Circle, Point, Polygon, Rect, Shape, Vector};
//!
//! let a = Point::new(1.0, 1.0);
//! let b = a + Vector::new(3.0, 4.0);
//! assert_eq!((b - a).length(), 5.0);
//!
//! let rect = Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 3.0));
//! assert_eq!(rect.area(), 6.0);
//!
//! let triangle = Polygon::new(vec![
//!     Point::new(0.0, 0.0),
//!     Point::new(4.0, 0.0),
//!     Point::new(0.0, 3.0),
//! ]);
//! assert_eq!(triangle.perimeter(), 12.0);
//!
//! let shapes: [&dyn Shape; 3] = [&rect, &triangle, &Circle::new(a, 1.0)];
//! let total: f64 = shapes.iter().map(|s| s.area()).sum();
//! assert!(total > 12.0);
//! ```

mod point;
mod shape;

#[doc(inline)]
pub use point::{Point, Vector};
#[doc(inline)]
pub use shape::{Circle, Polygon, Rect, Shape, ShapeError};
