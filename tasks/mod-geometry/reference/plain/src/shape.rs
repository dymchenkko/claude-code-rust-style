//! Shapes with an area and a perimeter.

mod circle;
mod polygon;
mod rect;

pub use circle::Circle;
pub use polygon::Polygon;
pub use rect::Rect;

/// A closed 2D shape.
pub trait Shape {
    /// Enclosed area.
    fn area(&self) -> f64;
    /// Length of the boundary.
    fn perimeter(&self) -> f64;
}
