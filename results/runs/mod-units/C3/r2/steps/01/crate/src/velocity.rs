//! Units of velocity, and how they relate to length and time.

use core::ops::{Div, Mul};

use crate::unit::unit;
use crate::{Meters, Seconds};

unit!(
    /// A speed in meters per second (`m/s`).
    MetersPerSecond, "m/s"
);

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
