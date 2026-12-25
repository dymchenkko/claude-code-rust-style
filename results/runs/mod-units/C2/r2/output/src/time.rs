//! Units of time.

unit! {
    /// A duration in seconds.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::Seconds;
    ///
    /// assert_eq!(Seconds::new(90.0).to_string(), "90 s");
    /// ```
    Seconds, "s"
}

unit! {
    /// A duration in hours.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::{Hours, Seconds};
    ///
    /// assert_eq!(Seconds::from(Hours::new(1.0)), Seconds::new(3600.0));
    /// ```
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_to_seconds() {
        assert_eq!(Seconds::from(Hours::new(2.0)), Seconds::new(7200.0));
    }

    #[test]
    fn seconds_to_hours() {
        assert_eq!(Hours::from(Seconds::new(1800.0)), Hours::new(0.5));
    }
}
