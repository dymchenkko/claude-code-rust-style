/// A closed 2D shape with measurable area and perimeter.
pub trait Shape {
    /// The area enclosed by the shape (never negative).
    fn area(&self) -> f64;

    /// The length of the shape's boundary.
    fn perimeter(&self) -> f64;
}
