//! Primitive geometric values: points and vectors.
//!
//! A [`Point`] is a location in the plane; a [`Vector`] is a displacement.
//! The arithmetic operators keep the two apart: subtracting two points yields
//! a vector, and adding a vector to a point yields another point.

mod point;
mod vector;

pub use point::Point;
pub use vector::Vector;
