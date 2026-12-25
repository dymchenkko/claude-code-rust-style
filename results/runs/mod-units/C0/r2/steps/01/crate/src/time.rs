//! Time units.

const SECONDS_PER_HOUR: f64 = 3600.0;

unit! {
    /// Time in seconds (`s`).
    Seconds, "s"
}

unit! {
    /// Time in hours (`h`).
    Hours, "h"
}

impl From<Hours> for Seconds {
    fn from(h: Hours) -> Self {
        Seconds::new(h.value() * SECONDS_PER_HOUR)
    }
}

impl From<Seconds> for Hours {
    fn from(s: Seconds) -> Self {
        Hours::new(s.value() / SECONDS_PER_HOUR)
    }
}
