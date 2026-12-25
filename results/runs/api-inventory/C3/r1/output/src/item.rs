use crate::Category;

/// A single product registered in an [`Inventory`](crate::Inventory).
///
/// Items are created through [`Inventory::add`](crate::Inventory::add) and read via
/// [`Inventory::get`](crate::Inventory::get); their fields are only changed by the
/// inventory, so the values seen here are always consistent with it.
///
/// # Examples
///
/// ```
/// use stockroom::{Category, Inventory};
///
/// # fn main() -> Result<(), stockroom::Error> {
/// let mut inventory = Inventory::new();
/// inventory.add("SHIRT-M", "T-Shirt (M)", 1_299, Category::Clothing)?;
/// inventory.restock("SHIRT-M", 10)?;
///
/// let item = inventory.get("SHIRT-M").expect("item was just added");
/// assert_eq!(item.sku(), "SHIRT-M");
/// assert_eq!(item.name(), "T-Shirt (M)");
/// assert_eq!(item.price_cents(), 1_299);
/// assert_eq!(item.quantity(), 10);
/// assert_eq!(item.category(), Category::Clothing);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Item {
    sku: String,
    name: String,
    price_cents: u64,
    quantity: u32,
    category: Category,
}

impl Item {
    pub(crate) fn new(sku: String, name: String, price_cents: u64, category: Category) -> Self {
        Self {
            sku,
            name,
            price_cents,
            quantity: 0,
            category,
        }
    }

    /// Returns the item's SKU (stock keeping unit), its unique key in the inventory.
    #[must_use]
    pub fn sku(&self) -> &str {
        &self.sku
    }

    /// Returns the item's human-readable name.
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

    /// Returns the category the item belongs to.
    #[must_use]
    pub fn category(&self) -> Category {
        self.category
    }

    pub(crate) fn set_quantity(&mut self, quantity: u32) {
        self.quantity = quantity;
    }
}
