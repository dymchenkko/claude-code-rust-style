//! 2D geometry primitives: points, vectors and shapes.
//!
//! All coordinates are `f64`. The crate distinguishes between *positions*
//! ([`Point`]) and *displacements* ([`Vector`]), and only allows arithmetic
//! that is geometrically meaningful:
//!
//! | Expression         | Result     |
//! |--------------------|------------|
//! | `Point - Point`    | [`Vector`] |
//! | `Point + Vector`   | [`Point`]  |
//! | `Point - Vector`   | [`Point`]  |
//! | `Vector + Vector`  | [`Vector`] |
//! | `Vector - Vector`  | [`Vector`] |
//! | `Vector * f64`     | [`Vector`] |
//! | `-Vector`          | [`Vector`] |
//!
//! Adding two points, for example, does not compile.
//!
//! Closed figures implement the [`Shape`] trait, which reports their
//! [area](Shape::area) and [perimeter](Shape::perimeter). The provided shapes
//! are [`Rect`], [`Circle`] and [`Polygon`]. Each has a panicking `new`
//! constructor for values known to be valid, and a fallible `try_new` that
//! returns a [`ShapeError`] for input that may be invalid.
//!
//! Every public item is available directly from the crate root.
//!
//! # Examples
//!
//! ```
//! use geom::{Point, Polygon, Rect, Shape, Vector};
//!
//! let origin = Point::new(0.0, 0.0);
//! let corner = origin + Vector::new(4.0, 3.0);
//! assert_eq!((corner - origin).length(), 5.0);
//!
//! let rect = Rect::new(origin, corner);
//! assert_eq!(rect.area(), 12.0);
//!
//! let triangle = Polygon::new(vec![origin, Point::new(4.0, 0.0), corner]);
//! assert_eq!(triangle.area(), 6.0);
//! assert_eq!(triangle.perimeter(), 12.0);
//! ```

mod point;
mod shape;
mod vector;

#[doc(inline)]
pub use point::Point;
#[doc(inline)]
pub use shape::{Circle, Polygon, Rect, Shape, ShapeError};
#[doc(inline)]
pub use vector::Vector;
