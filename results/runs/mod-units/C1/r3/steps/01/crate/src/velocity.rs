//! Units of velocity.

use std::ops::{Div, Mul};

use crate::length::Meters;
use crate::macros::define_unit;
use crate::time::Seconds;

define_unit!(
    /// A velocity in meters per second.
    MetersPerSecond,
    "m/s"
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
