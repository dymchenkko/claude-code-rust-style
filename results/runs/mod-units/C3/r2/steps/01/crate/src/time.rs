//! Units of time.

use crate::unit::unit;

/// Seconds in one hour (60 minutes of 60 seconds each).
const SECONDS_PER_HOUR: f64 = 3600.0;

unit!(
    /// A duration in seconds (`s`), the SI base unit of time.
    Seconds, "s"
);

unit!(
    /// A duration in hours (`h`), equal to 3600 seconds.
    Hours, "h"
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
