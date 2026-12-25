use crate::Category;

/// A single stock-keeping unit tracked by an [`Inventory`](crate::Inventory).
///
/// Items are created through [`Inventory::add`](crate::Inventory::add) and
/// read through [`Inventory::get`](crate::Inventory::get). Their quantity can
/// only change through the inventory, which keeps its totals consistent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub(crate) sku: String,
    pub(crate) name: String,
    pub(crate) price_cents: u64,
    pub(crate) quantity: u32,
    pub(crate) category: Category,
}

impl Item {
    /// Returns the item's SKU, its unique identifier within the inventory.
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

    /// Returns the item's category.
    #[must_use]
    pub fn category(&self) -> Category {
        self.category
    }
}
