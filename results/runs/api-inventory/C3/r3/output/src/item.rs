use crate::Category;

/// A product tracked by an [`Inventory`](crate::Inventory).
///
/// Items are created by [`Inventory::add`](crate::Inventory::add) and read
/// via [`Inventory::get`](crate::Inventory::get); their quantity changes only
/// through the inventory.
///
/// # Examples
///
/// ```
/// use stockroom::{Category, Inventory};
///
/// # fn main() -> Result<(), stockroom::Error> {
/// let mut inventory = Inventory::new();
/// inventory.add("SHIRT-M", "T-shirt (M)", 1_500, Category::Clothing)?;
///
/// let item = inventory.get("SHIRT-M").expect("item was just added");
/// assert_eq!(item.sku(), "SHIRT-M");
/// assert_eq!(item.name(), "T-shirt (M)");
/// assert_eq!(item.price_cents(), 1_500);
/// assert_eq!(item.quantity(), 0);
/// assert_eq!(item.category(), Category::Clothing);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub(crate) sku: String,
    pub(crate) name: String,
    pub(crate) price_cents: u64,
    pub(crate) quantity: u32,
    pub(crate) category: Category,
}

impl Item {
    /// Returns the item's stock keeping unit, its unique key.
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
