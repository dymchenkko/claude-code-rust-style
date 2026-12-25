//! Units of time.

unit! {
    /// A duration in seconds (`s`).
    Seconds, "s"
}

unit! {
    /// A duration in hours (`h`).
    Hours, "h"
}

convert!(Hours = 3600.0 Seconds);
