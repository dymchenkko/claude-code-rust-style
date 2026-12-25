/// Common measurements of a closed 2D shape.
///
/// Every shape type in this crate implements `Shape`, so shapes of different
/// kinds can be handled uniformly, including as `dyn Shape` trait objects.
/// Each shape type also provides the same methods inherently, so you do not
/// need to import this trait just to measure a concrete shape.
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
/// let square = Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 2.0));
/// let dot = Circle::new(Point::new(5.0, 5.0), 0.0);
/// assert_eq!(total_area(&[&square, &dot]), 4.0);
/// ```
pub trait Shape {
    /// Returns the area enclosed by the shape. Never negative.
    fn area(&self) -> f64;

    /// Returns the length of the shape's boundary. Never negative.
    fn perimeter(&self) -> f64;
}
