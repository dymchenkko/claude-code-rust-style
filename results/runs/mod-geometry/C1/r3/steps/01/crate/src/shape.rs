//! The [`Shape`] trait and the closed shapes that implement it.

mod circle;
mod polygon;
mod rect;

pub use circle::Circle;
pub use polygon::Polygon;
pub use rect::Rect;

/// A closed 2D shape with a measurable area and perimeter.
///
/// The trait is object safe, so heterogeneous shapes can be stored together:
///
/// ```
/// use geom::{Circle, Point, Rect, Shape};
///
/// let shapes: Vec<Box<dyn Shape>> = vec![
///     Box::new(Rect::new(Point::new(0.0, 0.0), Point::new(1.0, 2.0))),
///     Box::new(Circle::new(Point::new(0.0, 0.0), 1.0)),
/// ];
/// let total: f64 = shapes.iter().map(|s| s.area()).sum();
/// assert!((total - (2.0 + std::f64::consts::PI)).abs() < 1e-12);
/// ```
pub trait Shape {
    /// Returns the area enclosed by the shape. Always non-negative.
    fn area(&self) -> f64;

    /// Returns the length of the shape's boundary.
    fn perimeter(&self) -> f64;
}
