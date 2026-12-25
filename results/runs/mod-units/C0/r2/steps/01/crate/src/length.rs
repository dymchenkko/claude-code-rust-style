//! Length units.

const METERS_PER_KILOMETER: f64 = 1000.0;

unit! {
    /// Length in meters (`m`).
    Meters, "m"
}

unit! {
    /// Length in kilometers (`km`).
    Kilometers, "km"
}

impl From<Kilometers> for Meters {
    fn from(km: Kilometers) -> Self {
        Meters::new(km.value() * METERS_PER_KILOMETER)
    }
}

impl From<Meters> for Kilometers {
    fn from(m: Meters) -> Self {
        Kilometers::new(m.value() / METERS_PER_KILOMETER)
    }
}
