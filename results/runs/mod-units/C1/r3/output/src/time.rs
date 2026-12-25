//! Units of time.

use crate::macros::define_unit;

const SECONDS_PER_HOUR: f64 = 3600.0;

define_unit!(
    /// A duration in seconds.
    Seconds,
    "s"
);

define_unit!(
    /// A duration in hours.
    Hours,
    "h"
);

impl From<Hours> for Seconds {
    fn from(h: Hours) -> Self {
        Self::new(h.value() * SECONDS_PER_HOUR)
    }
}

impl From<Seconds> for Hours {
    fn from(s: Seconds) -> Self {
        Self::new(s.value() / SECONDS_PER_HOUR)
    }
}
