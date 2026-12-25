//! Units of length.

use crate::macros::define_unit;

/// Number of meters in one kilometer, by definition of the SI prefix `kilo`.
const METERS_PER_KILOMETER: f64 = 1000.0;

define_unit! {
    /// A length in meters (`m`), the SI base unit of length.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::Meters;
    ///
    /// let total = Meters::new(1.5) + Meters::new(2.0);
    /// assert_eq!(total.to_string(), "3.5 m");
    /// ```
    Meters, "m"
}

define_unit! {
    /// A length in kilometers (`km`), equal to 1000 meters.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::{Kilometers, Meters};
    ///
    /// let meters = Meters::from(Kilometers::new(2.5));
    /// assert_eq!(meters, Meters::new(2500.0));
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
