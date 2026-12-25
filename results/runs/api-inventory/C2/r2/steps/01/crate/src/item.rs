use crate::Category;

/// A single product tracked by an [`Inventory`](crate::Inventory).
///
/// Items are created through [`Inventory::add`](crate::Inventory::add) and
/// read through [`Inventory::get`](crate::Inventory::get). Their stock level
/// can only change through the inventory, which keeps the inventory's
/// aggregate figures consistent.
#[derive(Debug, Clone, PartialEq, Eq)]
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

    /// Returns the stock keeping unit that uniquely identifies this item.
    #[must_use]
    pub fn sku(&self) -> &str {
        &self.sku
    }

    /// Returns the human-readable name of this item.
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

    /// Returns the category this item belongs to.
    #[must_use]
    pub fn category(&self) -> Category {
        self.category
    }

    /// Returns the value of the stock on hand, that is price times quantity,
    /// in cents.
    ///
    /// This never overflows: the owning inventory rejects any change that
    /// would make it exceed `u64::MAX`.
    #[must_use]
    pub fn value_cents(&self) -> u64 {
        self.price_cents * u64::from(self.quantity)
    }

    pub(crate) fn set_quantity(&mut self, quantity: u32) {
        self.quantity = quantity;
    }
}
