//! Units of velocity, and how they relate to length and time.

use core::ops::{Div, Mul};

use crate::length::Meters;
use crate::time::Seconds;
use crate::unit::define_unit;

define_unit! {
    /// A velocity in meters per second.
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
