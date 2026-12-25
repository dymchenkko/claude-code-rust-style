//! Closed 2D shapes and the [`Shape`] trait they share.

mod circle;
mod polygon;
mod rect;

pub use circle::Circle;
pub use polygon::Polygon;
pub use rect::Rect;

/// A closed region of the plane with a measurable area and perimeter.
///
/// Every shape in this module also exposes `area` and `perimeter` as inherent
/// methods, so they can be called without importing this trait. Use the trait
/// when writing code that is generic over shapes.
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
/// let rect = Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 2.0));
/// let circle = Circle::new(Point::new(5.0, 5.0), 1.0);
/// let total = total_area(&[&rect, &circle]);
/// assert!((total - (4.0 + std::f64::consts::PI)).abs() < 1e-12);
/// ```
pub trait Shape {
    /// Returns the area enclosed by the shape.
    fn area(&self) -> f64;

    /// Returns the length of the shape's boundary.
    fn perimeter(&self) -> f64;
}
