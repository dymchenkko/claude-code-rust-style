//! Units of length.

use crate::macros::define_unit;

const METERS_PER_KILOMETER: f64 = 1000.0;

define_unit!(
    /// A length in meters.
    Meters,
    "m"
);

define_unit!(
    /// A length in kilometers.
    Kilometers,
    "km"
);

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
