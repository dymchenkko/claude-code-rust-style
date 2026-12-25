//! Closed 2D shapes and the [`Shape`] trait they share.

mod circle;
mod polygon;
mod rect;

pub use circle::Circle;
pub use polygon::Polygon;
pub use rect::Rect;

/// A closed region of the plane with a measurable area and perimeter.
///
/// The trait is object safe, so shapes of different types can be stored
/// together as `dyn Shape`:
///
/// ```
/// use geom::{Circle, Point, Rect, Shape};
///
/// let shapes: Vec<Box<dyn Shape>> = vec![
///     Box::new(Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 3.0))),
///     Box::new(Circle::new(Point::new(0.0, 0.0), 1.0)),
/// ];
/// let total_area: f64 = shapes.iter().map(|s| s.area()).sum();
/// assert!((total_area - (6.0 + std::f64::consts::PI)).abs() < 1e-12);
/// ```
pub trait Shape {
    /// Returns the area enclosed by the shape. Never negative.
    fn area(&self) -> f64;

    /// Returns the length of the shape's boundary.
    fn perimeter(&self) -> f64;
}
