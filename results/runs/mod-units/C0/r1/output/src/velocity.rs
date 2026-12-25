//! Units of velocity, and the arithmetic linking them to length and time.

use core::ops::{Div, Mul};

use crate::length::Meters;
use crate::time::Seconds;

unit! {
    /// A velocity in meters per second (`m/s`).
    MetersPerSecond, "m/s"
}

/// `Meters / Seconds = MetersPerSecond`
impl Div<Seconds> for Meters {
    type Output = MetersPerSecond;
    #[inline]
    fn div(self, rhs: Seconds) -> MetersPerSecond {
        MetersPerSecond::new(self.value() / rhs.value())
    }
}

/// `MetersPerSecond * Seconds = Meters`
impl Mul<Seconds> for MetersPerSecond {
    type Output = Meters;
    #[inline]
    fn mul(self, rhs: Seconds) -> Meters {
        Meters::new(self.value() * rhs.value())
    }
}
