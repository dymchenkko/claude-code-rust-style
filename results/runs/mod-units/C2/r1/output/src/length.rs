//! Units of length.

use crate::macros::{scale_conversion, unit};

unit! {
    /// A length in meters.
    Meters, "m"
}

unit! {
    /// A length in kilometers.
    Kilometers, "km"
}

scale_conversion!(Kilometers, Meters, 1000.0);
