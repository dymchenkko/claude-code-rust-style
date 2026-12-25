//! Units of time.

use crate::macros::define_unit;

/// Number of seconds in one hour (60 minutes of 60 seconds each).
const SECONDS_PER_HOUR: f64 = 3600.0;

define_unit! {
    /// A duration in seconds (`s`), the SI base unit of time.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::Seconds;
    ///
    /// let half = Seconds::new(90.0) / 2.0;
    /// assert_eq!(half.to_string(), "45 s");
    /// ```
    Seconds, "s"
}

define_unit! {
    /// A duration in hours (`h`), equal to 3600 seconds.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::{Hours, Seconds};
    ///
    /// let seconds = Seconds::from(Hours::new(0.5));
    /// assert_eq!(seconds, Seconds::new(1800.0));
    /// ```
    Hours, "h"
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
