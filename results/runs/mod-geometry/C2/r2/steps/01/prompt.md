Create the first version of `geom`, a 2D geometry library. It will grow to around thirty types
(transforms, curves, intersections), so organize the code into modules now. Make it easy for
users to import the types they need. The types below must also be reachable directly from the
crate root (for example `geom::Point`).

- `Point::new(x, y)` and `Vector::new(x, y)` with `f64` coordinates, readable with `x()` and
  `y()`.
- Arithmetic: `Point - Point = Vector`, `Point + Vector = Point`, `Point - Vector = Point`,
  `Vector + Vector`, `Vector - Vector`, `Vector * f64`, `-Vector`, plus `Vector::dot(self, other)`
  and `Vector::length(self)`.
- A `Shape` trait with `area(&self) -> f64` and `perimeter(&self) -> f64`, implemented by:
  - `Rect::new(min: Point, max: Point)`, an axis-aligned rectangle (`min` is the corner with the
    smaller coordinates)
  - `Circle::new(center: Point, radius: f64)`
  - `Polygon::new(points: Vec<Point>)`, a simple polygon with at least 3 vertices in order
    (use the shoelace formula for the area)

Include tests.

Follow Microsoft's Pragmatic Rust Guidelines.
