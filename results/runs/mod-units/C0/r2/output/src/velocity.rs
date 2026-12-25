//! Velocity units.

use crate::{Meters, Seconds};
use core::ops::{Div, Mul};

unit! {
    /// Velocity in meters per second (`m/s`).
    MetersPerSecond, "m/s"
}

/// `Meters / Seconds = MetersPerSecond`
impl Div<Seconds> for Meters {
    type Output = MetersPerSecond;
    fn div(self, rhs: Seconds) -> MetersPerSecond {
        MetersPerSecond::new(self.value() / rhs.value())
    }
}

/// `MetersPerSecond * Seconds = Meters`
impl Mul<Seconds> for MetersPerSecond {
    type Output = Meters;
    fn mul(self, rhs: Seconds) -> Meters {
        Meters::new(self.value() * rhs.value())
    }
}
