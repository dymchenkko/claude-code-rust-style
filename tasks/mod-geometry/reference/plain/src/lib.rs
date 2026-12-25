//! 2D geometry.
//!
//! The most common types are re-exported at the crate root.

pub mod primitives;
pub mod shape;

pub use primitives::{Point, Vector};
pub use shape::{Circle, Polygon, Rect, Shape};
