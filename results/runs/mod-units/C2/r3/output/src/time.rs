//! Units of time.

const SECONDS_PER_HOUR: f64 = 3600.0;

define_unit! {
    /// A duration in seconds (`s`).
    Seconds, "s", "seconds"
}

define_unit! {
    /// A duration in hours (`h`).
    Hours, "h", "hours"
}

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
