//! Closed 2D shapes and the [`Shape`] trait they implement.

mod circle;
mod polygon;
mod rect;

pub use circle::Circle;
pub use polygon::Polygon;
pub use rect::Rect;

/// A closed 2D shape with measurable area and perimeter.
pub trait Shape {
    /// The area enclosed by the shape (always non-negative).
    fn area(&self) -> f64;

    /// The length of the shape's boundary.
    fn perimeter(&self) -> f64;
}
