//! Checks that the public types are reachable from the crate root and from
//! their modules, and that both paths name the same types.

#![expect(
    clippy::float_cmp,
    reason = "test values are exactly representable, so exact comparison is intended"
)]

use geom::{Circle, Point, Polygon, Rect, Shape, Vector};

#[test]
fn root_and_module_paths_are_the_same_types() {
    fn same_type<T>(_: T, _: T) {}

    let origin = Point::new(1.0, 2.0);
    let corner = origin + Vector::new(3.0, 4.0);
    same_type(origin, geom::primitive::Point::new(1.0, 2.0));
    same_type(corner - origin, geom::primitive::Vector::new(3.0, 4.0));
    same_type(
        Rect::new(origin, corner),
        geom::shape::Rect::new(origin, corner),
    );
    same_type(
        Circle::new(origin, 1.0),
        geom::shape::Circle::new(origin, 1.0),
    );
    let vertices = vec![origin, corner, Point::new(4.0, 2.0)];
    same_type(
        Polygon::new(vertices.clone()),
        geom::shape::Polygon::new(vertices),
    );
    let _: &dyn geom::shape::Shape = &Circle::new(origin, 1.0) as &dyn Shape;
}

#[test]
fn shapes_work_through_trait_objects() {
    let shapes: Vec<Box<dyn Shape>> = vec![
        Box::new(Rect::new(Point::new(0.0, 0.0), Point::new(3.0, 4.0))),
        Box::new(Polygon::new(vec![
            Point::new(0.0, 0.0),
            Point::new(3.0, 0.0),
            Point::new(3.0, 4.0),
            Point::new(0.0, 4.0),
        ])),
    ];
    for s in &shapes {
        assert_eq!(s.area(), 12.0);
        assert_eq!(s.perimeter(), 14.0);
    }
}

#[test]
fn types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Point>();
    assert_send_sync::<Vector>();
    assert_send_sync::<Rect>();
    assert_send_sync::<Circle>();
    assert_send_sync::<Polygon>();
}
