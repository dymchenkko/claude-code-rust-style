//! The [`Shape`] trait.

/// A closed 2D shape with a measurable area and perimeter.
pub trait Shape {
    /// Returns the area enclosed by the shape.
    fn area(&self) -> f64;

    /// Returns the length of the shape's boundary.
    fn perimeter(&self) -> f64;
}
