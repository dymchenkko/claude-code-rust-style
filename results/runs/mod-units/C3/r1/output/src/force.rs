//! Units of force.

use crate::macros::define_unit;

define_unit! {
    /// A force in newtons (`N`), the SI derived unit of force.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::Newtons;
    ///
    /// let net = Newtons::new(10.0) - Newtons::new(2.5);
    /// assert_eq!(net.to_string(), "7.5 N");
    /// ```
    Newtons, "N"
}
