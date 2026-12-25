//! Units of velocity.

use core::ops::{Div, Mul};

use crate::{Meters, Seconds};

unit! {
    /// A velocity in meters per second.
    ///
    /// Dividing [`Meters`] by [`Seconds`] produces this unit, and multiplying it by
    /// [`Seconds`] gives back [`Meters`].
    ///
    /// # Examples
    ///
    /// ```
    /// use units::{Meters, MetersPerSecond, Seconds};
    ///
    /// let speed = Meters::new(100.0) / Seconds::new(4.0);
    /// assert_eq!(speed, MetersPerSecond::new(25.0));
    /// assert_eq!(speed * Seconds::new(2.0), Meters::new(50.0));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meters_divided_by_seconds() {
        assert_eq!(
            Meters::new(10.0) / Seconds::new(2.0),
            MetersPerSecond::new(5.0)
        );
    }

    #[test]
    fn velocity_times_seconds() {
        assert_eq!(
            MetersPerSecond::new(3.0) * Seconds::new(4.0),
            Meters::new(12.0)
        );
    }
}
