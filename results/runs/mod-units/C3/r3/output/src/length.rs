//! Length units.

use crate::macros::unit;

/// Number of meters in one kilometer (SI prefix *kilo* = 10³).
const METERS_PER_KILOMETER: f64 = 1_000.0;

unit! {
    /// A length in meters (`m`), the SI base unit of length.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::Meters;
    ///
    /// let total = Meters::new(1.5) + Meters::new(2.0);
    /// assert_eq!(total, Meters::new(3.5));
    /// assert_eq!(total.to_string(), "3.5 m");
    /// ```
    Meters, "m"
}

unit! {
    /// A length in kilometers (`km`); one kilometer is 1000 meters.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::{Kilometers, Meters};
    ///
    /// let m = Meters::from(Kilometers::new(2.5));
    /// assert_eq!(m, Meters::new(2_500.0));
    /// ```
    Kilometers, "km"
}

impl From<Kilometers> for Meters {
    fn from(km: Kilometers) -> Self {
        Self::new(km.value() * METERS_PER_KILOMETER)
    }
}

impl From<Meters> for Kilometers {
    fn from(m: Meters) -> Self {
        Self::new(m.value() / METERS_PER_KILOMETER)
    }
}
