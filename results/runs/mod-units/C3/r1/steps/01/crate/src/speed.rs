//! Units of speed.

use std::ops::{Div, Mul};

use crate::macros::define_unit;
use crate::{Meters, Seconds};

define_unit! {
    /// A speed in meters per second (`m/s`).
    ///
    /// Obtained by dividing [`Meters`] by [`Seconds`]; multiplying it by
    /// [`Seconds`] gives back [`Meters`].
    ///
    /// # Examples
    ///
    /// ```
    /// use units::{Meters, MetersPerSecond, Seconds};
    ///
    /// let speed = Meters::new(100.0) / Seconds::new(8.0);
    /// assert_eq!(speed, MetersPerSecond::new(12.5));
    /// assert_eq!(speed * Seconds::new(2.0), Meters::new(25.0));
    /// ```
    MetersPerSecond, "m/s"
}

impl Div<Seconds> for Meters {
    type Output = MetersPerSecond;

    fn div(self, rhs: Seconds) -> MetersPerSecond {
        MetersPerSecond::new(self.value() / rhs.value())
    }
}

impl Mul<Seconds> for MetersPerSecond {
    type Output = Meters;

    fn mul(self, rhs: Seconds) -> Meters {
        Meters::new(self.value() * rhs.value())
    }
}
