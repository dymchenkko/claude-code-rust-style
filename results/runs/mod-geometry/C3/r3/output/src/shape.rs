//! Closed figures with an area and a perimeter.

mod circle;
mod error;
mod polygon;
mod rect;

pub use circle::Circle;
pub use error::ShapeError;
pub use polygon::Polygon;
pub use rect::Rect;

/// A closed 2D figure with a measurable area and perimeter.
///
/// # Examples
///
/// Code can be written against any shape:
///
/// ```
/// use geom::{Circle, Point, Rect, Shape};
///
/// fn total_area(shapes: &[&dyn Shape]) -> f64 {
///     shapes.iter().map(|s| s.area()).sum()
/// }
///
/// let rect = Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 3.0));
/// let circle = Circle::new(Point::new(0.0, 0.0), 1.0);
/// let total = total_area(&[&rect, &circle]);
/// assert!((total - (6.0 + std::f64::consts::PI)).abs() < 1e-12);
/// ```
pub trait Shape {
    /// Returns the area enclosed by the shape; never negative.
    fn area(&self) -> f64;

    /// Returns the length of the shape's boundary.
    fn perimeter(&self) -> f64;
}
