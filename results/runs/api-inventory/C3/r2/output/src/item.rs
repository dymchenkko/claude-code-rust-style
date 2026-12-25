use std::fmt::{self, Display, Formatter};

/// The department an item belongs to.
///
/// This enum is `#[non_exhaustive]`: more categories will be added in future
/// releases, so `match` statements outside this crate need a wildcard arm.
///
/// # Examples
///
/// ```
/// use stockroom::Category;
///
/// assert_eq!(Category::Grocery.to_string(), "grocery");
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
            Self::Electronics => "electronics",
            Self::Grocery => "grocery",
            Self::Clothing => "clothing",
        })
    }
}

/// A single stock-keeping unit tracked by an [`Inventory`](crate::Inventory).
///
/// Items are created through [`Inventory::add`](crate::Inventory::add) and
/// read through [`Inventory::get`](crate::Inventory::get). They cannot be
/// modified directly; stock levels change only through
/// [`Inventory::restock`](crate::Inventory::restock) and
/// [`Inventory::sell`](crate::Inventory::sell).
///
/// # Examples
///
/// ```
/// use stockroom::{Category, Inventory};
///
/// let mut inv = Inventory::new();
/// inv.add("TSHIRT-M", "T-shirt (M)", 1_499, Category::Clothing)?;
///
/// let item = inv.get("TSHIRT-M").expect("item was just added");
/// assert_eq!(item.name(), "T-shirt (M)");
/// assert_eq!(item.price_cents(), 1_499);
/// assert_eq!(item.quantity(), 0);
/// # Ok::<(), stockroom::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Item {
    pub(crate) sku: String,
    pub(crate) name: String,
    pub(crate) price_cents: u64,
    pub(crate) quantity: u32,
    pub(crate) category: Category,
}

impl Item {
    /// Returns the item's SKU.
    #[must_use]
    pub fn sku(&self) -> &str {
        &self.sku
    }

    /// Returns the item's display name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the unit price in cents.
    #[must_use]
    pub fn price_cents(&self) -> u64 {
        self.price_cents
    }

    /// Returns the number of units currently in stock.
    #[must_use]
    pub fn quantity(&self) -> u32 {
        self.quantity
    }

    /// Returns the item's category.
    #[must_use]
    pub fn category(&self) -> Category {
        self.category
    }
}
