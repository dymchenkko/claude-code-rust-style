//! Units of mass.

use crate::macros::define_unit;

define_unit! {
    /// A mass in kilograms (`kg`), the SI base unit of mass.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::Kilograms;
    ///
    /// assert!(Kilograms::new(2.0) > Kilograms::new(1.5));
    /// assert_eq!(Kilograms::new(3.0).to_string(), "3 kg");
    /// ```
    Kilograms, "kg"
}
