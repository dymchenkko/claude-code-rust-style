//! Convenience re-exports of the most commonly used types and traits.
//!
//! ```
//! use geom::prelude::*;
//!
//! let c = Circle::new(Point::new(0.0, 0.0), 1.0);
//! assert!((c.area() - std::f64::consts::PI).abs() < 1e-12);
//! ```

pub use crate::primitives::{Point, Vector};
pub use crate::shapes::{Circle, Polygon, Rect, Shape};
