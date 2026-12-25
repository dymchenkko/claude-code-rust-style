//! Units of force.

unit! {
    /// A force in newtons.
    ///
    /// # Examples
    ///
    /// ```
    /// use units::Newtons;
    ///
    /// assert_eq!((Newtons::new(9.0) / 2.0).to_string(), "4.5 N");
    /// ```
    Newtons, "N"
}
