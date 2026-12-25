//! Units of time.

use crate::macros::{scale_conversion, unit};

unit! {
    /// A duration in seconds.
    Seconds, "s"
}

unit! {
    /// A duration in hours.
    Hours, "h"
}

scale_conversion!(Hours, Seconds, 3600.0);
