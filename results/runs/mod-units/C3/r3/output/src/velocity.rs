//! Velocity units and their relation to length and time.

use core::ops::{Div, Mul};

use crate::macros::unit;
use crate::{Meters, Seconds};

unit! {
    /// A speed in meters per second (`m/s`).
    ///
    /// Produced by dividing [`Meters`] by [`Seconds`]; multiplying it by
    /// [`Seconds`] gives back [`Meters`].
    ///
    /// # Examples
    ///
    /// ```
    /// use units::{Meters, MetersPerSecond, Seconds};
    ///
    /// let v = Meters::new(100.0) / Seconds::new(20.0);
    /// assert_eq!(v, MetersPerSecond::new(5.0));
    /// assert_eq!(v * Seconds::new(3.0), Meters::new(15.0));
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

impl Mul<MetersPerSecond> for Seconds {
    type Output = Meters;

    fn mul(self, rhs: MetersPerSecond) -> Meters {
        rhs * self
    }
}
