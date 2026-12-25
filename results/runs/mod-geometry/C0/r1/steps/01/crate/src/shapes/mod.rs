//! Closed 2D shapes and the [`Shape`] trait they share.

mod circle;
mod polygon;
mod rect;

pub use circle::Circle;
pub use polygon::Polygon;
pub use rect::Rect;

/// A closed region of the plane with a measurable area and perimeter.
pub trait Shape {
    /// The area enclosed by the shape.
    fn area(&self) -> f64;

    /// The length of the shape's boundary.
    fn perimeter(&self) -> f64;
}
