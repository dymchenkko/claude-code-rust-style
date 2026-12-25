#[macro_use]
mod support;

use geom::{Circle, Point, Polygon, Rect, Shape, Vector};

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn point_vector_arithmetic() {
    let a = v!(Point::new(1.0, 2.0));
    let b = v!(Point::new(4.0, 6.0));
    let d: Vector = b - a;
    assert!(close(d.x(), 3.0) && close(d.y(), 4.0));
    assert!(close(d.length(), 5.0));
    let moved: Point = a + d;
    assert!(close(moved.x(), 4.0) && close(moved.y(), 6.0));
    let back: Point = moved - d;
    assert!(close(back.x(), 1.0));
    let u = v!(Vector::new(1.0, 0.0));
    let w = v!(Vector::new(0.0, 2.0));
    let sum: Vector = u + w;
    let diff: Vector = u - w;
    let scaled: Vector = w * 3.0;
    let neg: Vector = -u;
    assert!(close(sum.y(), 2.0) && close(diff.y(), -2.0) && close(scaled.y(), 6.0) && close(neg.x(), -1.0));
    assert!(close(u.dot(w), 0.0));
    assert!(close(sum.dot(sum), 5.0));
}

#[test]
fn shapes() {
    let rect = v!(Rect::new(v!(Point::new(0.0, 0.0)), v!(Point::new(3.0, 2.0))));
    assert!(close(rect.area(), 6.0) && close(rect.perimeter(), 10.0));
    let circle = v!(Circle::new(v!(Point::new(0.0, 0.0)), 2.0));
    assert!(close(circle.area(), std::f64::consts::PI * 4.0));
    assert!(close(circle.perimeter(), std::f64::consts::PI * 4.0));
    let tri = v!(Polygon::new(vec![v!(Point::new(0.0, 0.0)), v!(Point::new(4.0, 0.0)), v!(Point::new(0.0, 3.0))]));
    assert!(close(tri.area(), 6.0));
    assert!(close(tri.perimeter(), 12.0));
}

#[test]
fn shapes_through_the_trait() {
    fn total<S: Shape>(shapes: &[S]) -> f64 {
        shapes.iter().map(Shape::area).sum()
    }
    let squares = vec![
        v!(Rect::new(v!(Point::new(0.0, 0.0)), v!(Point::new(1.0, 1.0)))),
        v!(Rect::new(v!(Point::new(0.0, 0.0)), v!(Point::new(2.0, 2.0)))),
    ];
    assert!(close(total(&squares), 5.0));
}
