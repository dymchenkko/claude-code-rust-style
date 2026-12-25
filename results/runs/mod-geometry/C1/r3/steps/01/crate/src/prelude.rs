//! Convenience re-exports of the most commonly used types and traits.
//!
//! ```
//! use geom::prelude::*;
//!
//! let circle = Circle::new(Point::new(0.0, 0.0), 1.0);
//! assert_eq!(circle.radius(), 1.0);
//! ```

pub use crate::primitive::{Point, Vector};
pub use crate::shape::{Circle, Polygon, Rect, Shape};
