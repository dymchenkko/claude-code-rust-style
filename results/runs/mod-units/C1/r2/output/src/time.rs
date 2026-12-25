//! Units of time.

unit! {
    /// A duration in seconds.
    Seconds, "s"
}

unit! {
    /// A duration in hours.
    Hours, "h"
}

const SECONDS_PER_HOUR: f64 = 3600.0;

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
