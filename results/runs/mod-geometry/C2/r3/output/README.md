# geom

A 2D geometry library.

```rust
use geom::{Circle, Point, Polygon, Rect, Shape, Vector};

let p = Point::new(1.0, 2.0) + Vector::new(3.0, 4.0);
assert_eq!(p, Point::new(4.0, 6.0));

let shapes: Vec<Box<dyn Shape>> = vec![
    Box::new(Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 3.0))),
    Box::new(Circle::new(Point::new(0.0, 0.0), 1.0)),
    Box::new(Polygon::new(vec![
        Point::new(0.0, 0.0),
        Point::new(4.0, 0.0),
        Point::new(0.0, 3.0),
    ])),
];
let total: f64 = shapes.iter().map(|s| s.area()).sum();
assert!((total - (6.0 + std::f64::consts::PI + 6.0)).abs() < 1e-12);
```

## Layout

| Module            | Contents                               |
|-------------------|----------------------------------------|
| `geom::primitive` | `Point`, `Vector`                      |
| `geom::shape`     | `Shape` trait, `Rect`, `Circle`, `Polygon` |

Every public type is also re-exported from the crate root, so `geom::Point`
and `geom::primitive::Point` name the same type.
