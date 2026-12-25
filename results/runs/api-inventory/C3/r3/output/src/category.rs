use std::fmt::{self, Display, Formatter};

/// The department an item belongs to.
///
/// This enum is `#[non_exhaustive]`: more categories will be added in later
/// releases, so `match` expressions outside this crate need a wildcard arm.
///
/// # Examples
///
/// ```
/// use stockroom::Category;
///
/// assert_eq!(Category::Grocery.to_string(), "Grocery");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Category {
    /// Electronic devices and accessories.
    Electronics,
    /// Food and household consumables.
    Grocery,
    /// Apparel and accessories.
    Clothing,
}

impl Display for Category {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Electronics => "Electronics",
            Self::Grocery => "Grocery",
            Self::Clothing => "Clothing",
        })
    }
}
