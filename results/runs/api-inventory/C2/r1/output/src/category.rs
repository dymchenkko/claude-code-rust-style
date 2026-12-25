use std::fmt;

/// The department an [`Item`](crate::Item) belongs to.
///
/// More categories will be added in future releases, so this enum is
/// `#[non_exhaustive]`: `match` expressions on it outside this crate need a
/// wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Category {
    /// Electronic devices and accessories.
    Electronics,
    /// Food and household consumables.
    Grocery,
    /// Apparel and accessories.
    Clothing,
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Electronics => "Electronics",
            Self::Grocery => "Grocery",
            Self::Clothing => "Clothing",
        };
        f.write_str(name)
    }
}
