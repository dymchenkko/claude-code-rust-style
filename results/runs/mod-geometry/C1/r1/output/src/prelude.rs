//! Convenient imports for the most commonly used types and traits.
//!
//! ```
//! use geom::prelude::*;
//!
//! let circle = Circle::new(Point::new(0.0, 0.0), 1.0);
//! assert!((circle.area() - std::f64::consts::PI).abs() < 1e-12);
//! ```

pub use crate::primitives::{Point, Vector};
pub use crate::shapes::{Circle, Polygon, Rect, Shape};
