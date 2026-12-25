//! Closed 2D shapes and the [`Shape`] trait they share.

mod circle;
mod error;
mod polygon;
mod rect;

pub use circle::Circle;
pub use error::ShapeError;
pub use polygon::Polygon;
pub use rect::Rect;

/// A closed 2D shape with a measurable area and perimeter.
///
/// The trait is object safe, so heterogeneous collections can be stored as
/// `&dyn Shape` or `Box<dyn Shape>`.
///
/// # Examples
///
/// ```
/// use geom::{Circle, Point, Rect, Shape};
///
/// fn total_area(shapes: &[&dyn Shape]) -> f64 {
///     shapes.iter().map(|s| s.area()).sum()
/// }
///
/// let square = Rect::new(Point::new(0.0, 0.0), Point::new(1.0, 1.0));
/// let dot = Circle::new(Point::new(5.0, 5.0), 0.0);
/// assert_eq!(total_area(&[&square, &dot]), 1.0);
/// ```
pub trait Shape {
    /// Returns the area enclosed by the shape; never negative.
    fn area(&self) -> f64;

    /// Returns the length of the shape's boundary.
    fn perimeter(&self) -> f64;
}
