//! Shop inventory tracking.

use std::collections::HashMap;
use std::fmt;

/// Product category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Category {
    /// Electronics.
    Electronics,
    /// Food.
    Grocery,
    /// Apparel.
    Clothing,
}

/// A stocked item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    sku: String,
    name: String,
    price_cents: u64,
    quantity: u32,
    category: Category,
}

impl Item {
    /// Stock-keeping unit.
    pub fn sku(&self) -> &str {
        &self.sku
    }

    /// Display name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Unit price in cents.
    pub fn price_cents(&self) -> u64 {
        self.price_cents
    }

    /// Units in stock.
    pub fn quantity(&self) -> u32 {
        self.quantity
    }

    /// Category.
    pub fn category(&self) -> Category {
        self.category
    }
}

/// Why an inventory operation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InventoryError {
    /// The SKU is already registered.
    DuplicateSku,
    /// The SKU is not registered.
    UnknownSku,
    /// Not enough units in stock.
    InsufficientStock,
    /// The quantity would overflow.
    QuantityOverflow,
}

impl fmt::Display for InventoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            InventoryError::DuplicateSku => "SKU already exists",
            InventoryError::UnknownSku => "unknown SKU",
            InventoryError::InsufficientStock => "not enough stock",
            InventoryError::QuantityOverflow => "quantity overflow",
        })
    }
}

impl std::error::Error for InventoryError {}

/// All items in a shop, keyed by SKU.
#[derive(Debug, Clone, Default)]
pub struct Inventory {
    items: HashMap<String, Item>,
}

impl Inventory {
    /// Creates an empty inventory.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new item with quantity 0.
    ///
    /// # Errors
    ///
    /// Returns [`InventoryError::DuplicateSku`] if `sku` exists.
    pub fn add(&mut self, sku: &str, name: &str, price_cents: u64, category: Category) -> Result<(), InventoryError> {
        if self.items.contains_key(sku) {
            return Err(InventoryError::DuplicateSku);
        }
        let item = Item { sku: sku.to_string(), name: name.to_string(), price_cents, quantity: 0, category };
        self.items.insert(sku.to_string(), item);
        Ok(())
    }

    /// Adds `quantity` units.
    ///
    /// # Errors
    ///
    /// Returns [`InventoryError::UnknownSku`] or [`InventoryError::QuantityOverflow`].
    pub fn restock(&mut self, sku: &str, quantity: u32) -> Result<(), InventoryError> {
        let item = self.items.get_mut(sku).ok_or(InventoryError::UnknownSku)?;
        item.quantity = item.quantity.checked_add(quantity).ok_or(InventoryError::QuantityOverflow)?;
        Ok(())
    }

    /// Removes `quantity` units.
    ///
    /// # Errors
    ///
    /// Returns [`InventoryError::UnknownSku`] or [`InventoryError::InsufficientStock`].
    pub fn sell(&mut self, sku: &str, quantity: u32) -> Result<(), InventoryError> {
        let item = self.items.get_mut(sku).ok_or(InventoryError::UnknownSku)?;
        item.quantity = item.quantity.checked_sub(quantity).ok_or(InventoryError::InsufficientStock)?;
        Ok(())
    }

    /// Units in stock for `sku`.
    pub fn quantity_of(&self, sku: &str) -> Option<u32> {
        self.items.get(sku).map(Item::quantity)
    }

    /// Value of all stock in cents.
    pub fn total_value_cents(&self) -> u64 {
        self.items.values().map(|i| i.price_cents * u64::from(i.quantity)).sum()
    }

    /// Number of items in `category`.
    pub fn count_in(&self, category: Category) -> usize {
        self.items.values().filter(|i| i.category == category).count()
    }

    /// The item with `sku`.
    pub fn get(&self, sku: &str) -> Option<&Item> {
        self.items.get(sku)
    }
}
