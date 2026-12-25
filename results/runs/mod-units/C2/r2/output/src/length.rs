//! Units of length.

unit! {
    /// A length in meters.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::Meters;
    ///
    /// let total = Meters::new(1.5) + Meters::new(2.0);
    /// assert_eq!(total.to_string(), "3.5 m");
    /// ```
    Meters, "m"
}

unit! {
    /// A length in kilometers.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::{Kilometers, Meters};
    ///
    /// assert_eq!(Meters::from(Kilometers::new(2.0)), Meters::new(2000.0));
    /// ```
    Kilometers, "km"
}

const METERS_PER_KILOMETER: f64 = 1000.0;

impl From<Kilometers> for Meters {
    fn from(km: Kilometers) -> Self {
        Self::new(km.value() * METERS_PER_KILOMETER)
    }
}

impl From<Meters> for Kilometers {
    fn from(m: Meters) -> Self {
        Self::new(m.value() / METERS_PER_KILOMETER)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kilometers_to_meters() {
        assert_eq!(Meters::from(Kilometers::new(1.5)), Meters::new(1500.0));
    }

    #[test]
    fn meters_to_kilometers() {
        assert_eq!(Kilometers::from(Meters::new(250.0)), Kilometers::new(0.25));
    }
}
