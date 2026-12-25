//! Mass units.

use crate::macros::unit;

unit! {
    /// A mass in kilograms (`kg`), the SI base unit of mass.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::Kilograms;
    ///
    /// assert!(Kilograms::new(2.0) > Kilograms::new(1.5));
    /// assert_eq!(Kilograms::new(70.0).to_string(), "70 kg");
    /// ```
    Kilograms, "kg"
}
