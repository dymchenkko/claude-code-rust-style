//! Units of length.

use crate::unit::unit;

/// Meters in one kilometer, per the SI prefix `kilo-`.
const METERS_PER_KILOMETER: f64 = 1000.0;

unit!(
    /// A length in meters (`m`), the SI base unit of length.
    Meters, "m"
);

unit!(
    /// A length in kilometers (`km`), equal to 1000 meters.
    Kilometers, "km"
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
