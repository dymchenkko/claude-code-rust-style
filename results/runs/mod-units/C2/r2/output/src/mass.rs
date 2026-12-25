//! Units of mass.

unit! {
    /// A mass in kilograms.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::Kilograms;
    ///
    /// assert_eq!((Kilograms::new(2.0) * 3.0).to_string(), "6 kg");
    /// ```
    Kilograms, "kg"
}
