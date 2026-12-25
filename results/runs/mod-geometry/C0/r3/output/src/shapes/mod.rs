//! Closed 2D shapes and the [`Shape`] trait they implement.

mod circle;
mod polygon;
mod rect;
mod shape;

pub use circle::Circle;
pub use polygon::Polygon;
pub use rect::Rect;
pub use shape::Shape;
