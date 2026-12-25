use crate::{Point, Shape};

/// An axis-aligned rectangle.
///
/// The rectangle is stored as two opposite corners: `min`, the corner with
/// the smaller coordinates, and `max`, the corner with the larger ones.
/// Degenerate rectangles with zero width or height are allowed.
///
/// # Examples
///
/// ```
/// use geom::{Point, Rect};
///
/// let r = Rect::new(Point::new(1.0, 1.0), Point::new(4.0, 3.0));
/// assert_eq!(r.width(), 3.0);
/// assert_eq!(r.height(), 2.0);
/// assert_eq!(r.area(), 6.0);
/// assert_eq!(r.perimeter(), 10.0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    min: Point,
    max: Point,
}

impl Rect {
    /// Creates a rectangle spanning from the `min` corner to the `max` corner.
    ///
    /// # Panics
    ///
    /// Panics if `min.x() > max.x()` or `min.y() > max.y()`, or if any
    /// coordinate is NaN. Passing the corners in the wrong order is a
    /// programming error.
    ///
    /// # Examples
    ///
    /// ```
    /// use geom::{Point, Rect};
    ///
    /// let r = Rect::new(Point::new(-1.0, -1.0), Point::new(1.0, 1.0));
    /// assert_eq!(r.min(), Point::new(-1.0, -1.0));
    /// assert_eq!(r.max(), Point::new(1.0, 1.0));
    /// ```
    ///
    /// ```should_panic
    /// use geom::{Point, Rect};
    ///
    /// // `min` and `max` are swapped.
    /// let _ = Rect::new(Point::new(1.0, 1.0), Point::new(0.0, 0.0));
    /// ```
    #[must_use]
    pub fn new(min: Point, max: Point) -> Self {
        assert!(
            min.x() <= max.x() && min.y() <= max.y(),
            "Rect::new: `min` {min} must not exceed `max` {max} on either axis"
        );
        Self { min, max }
    }

    /// Returns the corner with the smaller coordinates.
    #[must_use]
    pub const fn min(&self) -> Point {
        self.min
    }

    /// Returns the corner with the larger coordinates.
    #[must_use]
    pub const fn max(&self) -> Point {
        self.max
    }

    /// Returns the extent along the x axis.
    #[must_use]
    pub fn width(&self) -> f64 {
        self.max.x() - self.min.x()
    }

    /// Returns the extent along the y axis.
    #[must_use]
    pub fn height(&self) -> f64 {
        self.max.y() - self.min.y()
    }

    /// Returns the area, `width * height`.
    #[must_use]
    pub fn area(&self) -> f64 {
        self.width() * self.height()
    }

    /// Returns the perimeter, `2 * (width + height)`.
    #[must_use]
    pub fn perimeter(&self) -> f64 {
        2.0 * (self.width() + self.height())
    }
}

impl Shape for Rect {
    fn area(&self) -> f64 {
        Self::area(self)
    }

    fn perimeter(&self) -> f64 {
        Self::perimeter(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
    }

    #[test]
    fn measurements() {
        let r = Rect::new(Point::new(-2.0, 1.0), Point::new(3.0, 4.0));
        assert!(approx_eq(r.width(), 5.0));
        assert!(approx_eq(r.height(), 3.0));
        assert!(approx_eq(r.area(), 15.0));
        assert!(approx_eq(r.perimeter(), 16.0));
    }

    #[test]
    fn trait_matches_inherent() {
        let r = Rect::new(Point::new(0.0, 0.0), Point::new(2.0, 5.0));
        let s: &dyn Shape = &r;
        assert!(approx_eq(s.area(), r.area()));
        assert!(approx_eq(s.perimeter(), r.perimeter()));
    }

    #[test]
    fn degenerate_rect_is_allowed() {
        let r = Rect::new(Point::new(1.0, 1.0), Point::new(1.0, 4.0));
        assert!(approx_eq(r.area(), 0.0));
        assert!(approx_eq(r.perimeter(), 6.0));
    }

    #[test]
    #[should_panic(expected = "must not exceed")]
    fn swapped_x_panics() {
        let _ = Rect::new(Point::new(1.0, 0.0), Point::new(0.0, 1.0));
    }

    #[test]
    #[should_panic(expected = "must not exceed")]
    fn swapped_y_panics() {
        let _ = Rect::new(Point::new(0.0, 1.0), Point::new(1.0, 0.0));
    }

    #[test]
    #[should_panic(expected = "must not exceed")]
    fn nan_panics() {
        let _ = Rect::new(Point::new(f64::NAN, 0.0), Point::new(1.0, 1.0));
    }
}
