//! Closed shapes and the [`Shape`] trait they share.

mod circle;
mod polygon;
mod rect;

pub use circle::Circle;
pub use polygon::Polygon;
pub use rect::Rect;

/// A closed 2D shape with a measurable area and perimeter.
///
/// The trait is object safe, so different shapes can be stored together as
/// `Box<dyn Shape>` or `&dyn Shape`.
///
/// # Examples
///
/// ```
/// use geom::{Circle, Point, Rect, Shape};
///
/// fn total_perimeter(shapes: &[&dyn Shape]) -> f64 {
///     shapes.iter().map(|s| s.perimeter()).sum()
/// }
///
/// let square = Rect::new(Point::new(0.0, 0.0), Point::new(1.0, 1.0));
/// let circle = Circle::new(Point::new(0.0, 0.0), 1.0);
/// let total = total_perimeter(&[&square, &circle]);
/// assert!((total - (4.0 + 2.0 * std::f64::consts::PI)).abs() < 1e-12);
/// ```
pub trait Shape {
    /// Returns the area enclosed by the shape; never negative.
    fn area(&self) -> f64;

    /// Returns the length of the shape's boundary.
    fn perimeter(&self) -> f64;
}
