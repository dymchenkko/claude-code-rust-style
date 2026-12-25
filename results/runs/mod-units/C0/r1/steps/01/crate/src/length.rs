//! Units of length.

unit! {
    /// A length in meters (`m`).
    Meters, "m"
}

unit! {
    /// A length in kilometers (`km`).
    Kilometers, "km"
}

convert!(Kilometers = 1000.0 Meters);
