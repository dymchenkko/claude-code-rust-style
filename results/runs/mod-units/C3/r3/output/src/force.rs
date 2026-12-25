//! Force units.

use crate::macros::unit;

unit! {
    /// A force in newtons (`N`), the SI derived unit of force (kg·m/s²).
    ///
    /// # Examples
    ///
    /// ```
    /// use units::Newtons;
    ///
    /// let net = Newtons::new(10.0) - Newtons::new(4.0);
    /// assert_eq!(net * 2.0, Newtons::new(12.0));
    /// assert_eq!(net.to_string(), "6 N");
    /// ```
    Newtons, "N"
}
