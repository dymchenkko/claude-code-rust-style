//! Units of velocity, and the arithmetic linking them to length and time.

use core::ops::{Div, Mul};

use crate::macros::unit;
use crate::{Meters, Seconds};

unit! {
    /// A velocity in meters per second.
    MetersPerSecond, "m/s"
}

/// Distance over time gives velocity.
impl Div<Seconds> for Meters {
    type Output = MetersPerSecond;

    fn div(self, rhs: Seconds) -> MetersPerSecond {
        MetersPerSecond::new(self.value() / rhs.value())
    }
}

/// Velocity over time gives distance.
impl Mul<Seconds> for MetersPerSecond {
    type Output = Meters;

    fn mul(self, rhs: Seconds) -> Meters {
        Meters::new(self.value() * rhs.value())
    }
}

/// Time multiplied by velocity gives distance.
impl Mul<MetersPerSecond> for Seconds {
    type Output = Meters;

    fn mul(self, rhs: MetersPerSecond) -> Meters {
        rhs * self
    }
}
