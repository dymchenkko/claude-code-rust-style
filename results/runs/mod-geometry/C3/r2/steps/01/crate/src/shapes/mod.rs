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
/// Every shape in this crate also offers `area` and `perimeter` as inherent
/// methods; the trait exists for code that is generic over shapes.
///
/// # Examples
///
/// ```
/// use geom::{Circle, Point, Rect, Shape};
///
/// fn describe(shape: &impl Shape) -> String {
///     format!("area {:.2}, perimeter {:.2}", shape.area(), shape.perimeter())
/// }
///
/// let rect = Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 1.0));
/// assert_eq!(describe(&rect), "area 2.00, perimeter 6.00");
///
/// let circle = Circle::new(Point::new(0.0, 0.0), 1.0);
/// assert_eq!(describe(&circle), "area 3.14, perimeter 6.28");
/// ```
pub trait Shape {
    /// Returns the area enclosed by the shape.
    fn area(&self) -> f64;

    /// Returns the length of the shape's boundary.
    fn perimeter(&self) -> f64;
}
