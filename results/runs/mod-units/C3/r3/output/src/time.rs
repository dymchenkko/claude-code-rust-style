//! Time units.

use crate::macros::unit;

/// Number of seconds in one hour (60 minutes × 60 seconds).
const SECONDS_PER_HOUR: f64 = 3_600.0;

unit! {
    /// A duration in seconds (`s`), the SI base unit of time.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::Seconds;
    ///
    /// let half = Seconds::new(10.0) / 2.0;
    /// assert_eq!(half.to_string(), "5 s");
    /// ```
    Seconds, "s"
}

unit! {
    /// A duration in hours (`h`); one hour is 3600 seconds.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::{Hours, Seconds};
    ///
    /// let h = Hours::from(Seconds::new(5_400.0));
    /// assert_eq!(h, Hours::new(1.5));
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
