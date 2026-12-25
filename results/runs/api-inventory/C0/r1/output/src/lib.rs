//! Shop inventory tracking.
//!
//! ```
//! use stockroom::{Category, Inventory};
//!
//! let mut inv = Inventory::new();
//! inv.add("TV-01", "Television", 49_999, Category::Electronics)?;
//! inv.restock("TV-01", 3)?;
//! inv.sell("TV-01", 1)?;
//! assert_eq!(inv.quantity_of("TV-01"), Some(2));
//! assert_eq!(inv.total_value_cents(), 99_998);
//! # Ok::<(), stockroom::InventoryError>(())
//! ```

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

/// The category an item belongs to.
///
/// Marked `#[non_exhaustive]` because more categories will be added in later
/// releases; downstream `match` expressions must include a wildcard arm so
/// that adding a category is not a breaking change.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Electronics,
    Grocery,
    Clothing,
}

/// A single stocked item. Read-only to callers; modify it through [`Inventory`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    sku: String,
    name: String,
    price_cents: u64,
    quantity: u32,
    category: Category,
}

impl Item {
    pub fn sku(&self) -> &str {
        &self.sku
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn price_cents(&self) -> u64 {
        self.price_cents
    }

    pub fn quantity(&self) -> u32 {
        self.quantity
    }

    pub fn category(&self) -> Category {
        self.category
    }
}

/// Reasons an inventory operation can fail. A failed operation never
/// modifies the inventory.
///
/// Marked `#[non_exhaustive]` so new failure kinds can be added without a
/// breaking change.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InventoryError {
    /// `add` was called with a SKU that is already registered.
    DuplicateSku { sku: String },
    /// The SKU is not registered.
    UnknownSku { sku: String },
    /// `sell` asked for more units than are in stock.
    InsufficientStock { sku: String, requested: u32, available: u32 },
    /// The operation would push a quantity past `u32::MAX`, or the total
    /// inventory value past `u64::MAX` cents.
    Overflow { sku: String },
}

impl fmt::Display for InventoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateSku { sku } => write!(f, "SKU {sku:?} already exists"),
            Self::UnknownSku { sku } => write!(f, "unknown SKU {sku:?}"),
            Self::InsufficientStock { sku, requested, available } => write!(
                f,
                "cannot sell {requested} of SKU {sku:?}: only {available} in stock"
            ),
            Self::Overflow { sku } => {
                write!(f, "restocking SKU {sku:?} would overflow quantity or total value")
            }
        }
    }
}

impl Error for InventoryError {}

/// A shop's inventory, keyed by SKU.
///
/// Invariant: the total value (price × quantity summed over all items) always
/// fits in a `u64`, so [`Inventory::total_value_cents`] is always exact.
#[derive(Debug, Clone, Default)]
pub struct Inventory {
    items: HashMap<String, Item>,
    total_value_cents: u64,
}

impl Inventory {
    /// Creates an empty inventory.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new item with quantity 0.
    ///
    /// Fails with [`InventoryError::DuplicateSku`] if the SKU already exists.
    pub fn add(
        &mut self,
        sku: impl Into<String>,
        name: impl Into<String>,
        price_cents: u64,
        category: Category,
    ) -> Result<(), InventoryError> {
        let sku = sku.into();
        if self.items.contains_key(&sku) {
            return Err(InventoryError::DuplicateSku { sku });
        }
        let item = Item {
            sku: sku.clone(),
            name: name.into(),
            price_cents,
            quantity: 0,
            category,
        };
        self.items.insert(sku, item);
        Ok(())
    }

    /// Increases an item's quantity.
    ///
    /// Fails with [`InventoryError::UnknownSku`] if the SKU is not registered,
    /// or [`InventoryError::Overflow`] if the new quantity would exceed
    /// `u32::MAX` or the total inventory value would exceed `u64::MAX` cents.
    pub fn restock(&mut self, sku: &str, quantity: u32) -> Result<(), InventoryError> {
        let item = self
            .items
            .get_mut(sku)
            .ok_or_else(|| InventoryError::UnknownSku { sku: sku.to_owned() })?;
        let overflow = || InventoryError::Overflow { sku: sku.to_owned() };
        let new_quantity = item.quantity.checked_add(quantity).ok_or_else(overflow)?;
        let new_total = item
            .price_cents
            .checked_mul(u64::from(quantity))
            .and_then(|added| self.total_value_cents.checked_add(added))
            .ok_or_else(overflow)?;
        item.quantity = new_quantity;
        self.total_value_cents = new_total;
        Ok(())
    }

    /// Decreases an item's quantity.
    ///
    /// Fails with [`InventoryError::UnknownSku`] if the SKU is not registered,
    /// or [`InventoryError::InsufficientStock`] if fewer than `quantity` units
    /// are in stock. On failure nothing changes.
    pub fn sell(&mut self, sku: &str, quantity: u32) -> Result<(), InventoryError> {
        let item = self
            .items
            .get_mut(sku)
            .ok_or_else(|| InventoryError::UnknownSku { sku: sku.to_owned() })?;
        let new_quantity =
            item.quantity
                .checked_sub(quantity)
                .ok_or_else(|| InventoryError::InsufficientStock {
                    sku: sku.to_owned(),
                    requested: quantity,
                    available: item.quantity,
                })?;
        // Cannot underflow: this item's share of the total is price × old quantity.
        self.total_value_cents -= item.price_cents * u64::from(quantity);
        item.quantity = new_quantity;
        Ok(())
    }

    /// Returns the quantity in stock, or `None` if the SKU is not registered.
    pub fn quantity_of(&self, sku: &str) -> Option<u32> {
        self.items.get(sku).map(Item::quantity)
    }

    /// Returns price × quantity summed over all items, in cents.
    pub fn total_value_cents(&self) -> u64 {
        self.total_value_cents
    }

    /// Returns the number of distinct items (SKUs) in `category`, regardless
    /// of their quantity.
    pub fn count_in(&self, category: Category) -> usize {
        self.items.values().filter(|i| i.category == category).count()
    }

    /// Returns the item with this SKU, or `None` if it is not registered.
    pub fn get(&self, sku: &str) -> Option<&Item> {
        self.items.get(sku)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Inventory {
        let mut inv = Inventory::new();
        inv.add("TV-01", "Television", 50_000, Category::Electronics).unwrap();
        inv.add("APL-01", "Apple", 50, Category::Grocery).unwrap();
        inv.add("SHIRT-01", "T-shirt", 1_500, Category::Clothing).unwrap();
        inv
    }

    #[test]
    fn new_inventory_is_empty() {
        let inv = Inventory::new();
        assert_eq!(inv.total_value_cents(), 0);
        assert_eq!(inv.count_in(Category::Electronics), 0);
        assert_eq!(inv.quantity_of("X"), None);
        assert!(inv.get("X").is_none());
    }

    #[test]
    fn add_registers_item_with_zero_quantity() {
        let inv = sample();
        let item = inv.get("TV-01").unwrap();
        assert_eq!(item.sku(), "TV-01");
        assert_eq!(item.name(), "Television");
        assert_eq!(item.price_cents(), 50_000);
        assert_eq!(item.quantity(), 0);
        assert_eq!(item.category(), Category::Electronics);
        assert_eq!(inv.quantity_of("TV-01"), Some(0));
    }

    #[test]
    fn add_duplicate_sku_fails_and_keeps_original() {
        let mut inv = sample();
        inv.restock("TV-01", 2).unwrap();
        let err = inv.add("TV-01", "Other", 1, Category::Grocery).unwrap_err();
        assert_eq!(err, InventoryError::DuplicateSku { sku: "TV-01".into() });
        let item = inv.get("TV-01").unwrap();
        assert_eq!(item.name(), "Television");
        assert_eq!(item.quantity(), 2);
        assert_eq!(inv.count_in(Category::Grocery), 1);
    }

    #[test]
    fn add_accepts_owned_strings() {
        let mut inv = Inventory::new();
        inv.add(String::from("A"), String::from("Thing"), 1, Category::Grocery).unwrap();
        assert!(inv.get("A").is_some());
    }

    #[test]
    fn restock_increases_quantity() {
        let mut inv = sample();
        inv.restock("APL-01", 10).unwrap();
        inv.restock("APL-01", 5).unwrap();
        assert_eq!(inv.quantity_of("APL-01"), Some(15));
    }

    #[test]
    fn restock_unknown_sku_fails() {
        let mut inv = sample();
        let err = inv.restock("NOPE", 1).unwrap_err();
        assert_eq!(err, InventoryError::UnknownSku { sku: "NOPE".into() });
        assert_eq!(inv.quantity_of("NOPE"), None);
    }

    #[test]
    fn restock_quantity_overflow_fails_and_changes_nothing() {
        let mut inv = Inventory::new();
        inv.add("FREE", "Freebie", 0, Category::Grocery).unwrap();
        inv.restock("FREE", u32::MAX).unwrap();
        let err = inv.restock("FREE", 1).unwrap_err();
        assert_eq!(err, InventoryError::Overflow { sku: "FREE".into() });
        assert_eq!(inv.quantity_of("FREE"), Some(u32::MAX));
    }

    #[test]
    fn restock_value_overflow_fails_and_changes_nothing() {
        let mut inv = Inventory::new();
        inv.add("GOLD", "Gold bar", u64::MAX / 2, Category::Electronics).unwrap();
        inv.restock("GOLD", 2).unwrap();
        assert_eq!(inv.total_value_cents(), u64::MAX - 1);
        let err = inv.restock("GOLD", 1).unwrap_err();
        assert_eq!(err, InventoryError::Overflow { sku: "GOLD".into() });
        assert_eq!(inv.quantity_of("GOLD"), Some(2));
        assert_eq!(inv.total_value_cents(), u64::MAX - 1);
    }

    #[test]
    fn sell_decreases_quantity() {
        let mut inv = sample();
        inv.restock("SHIRT-01", 10).unwrap();
        inv.sell("SHIRT-01", 4).unwrap();
        assert_eq!(inv.quantity_of("SHIRT-01"), Some(6));
        inv.sell("SHIRT-01", 6).unwrap();
        assert_eq!(inv.quantity_of("SHIRT-01"), Some(0));
    }

    #[test]
    fn sell_more_than_in_stock_fails_and_changes_nothing() {
        let mut inv = sample();
        inv.restock("SHIRT-01", 3).unwrap();
        let before = inv.total_value_cents();
        let err = inv.sell("SHIRT-01", 4).unwrap_err();
        assert_eq!(
            err,
            InventoryError::InsufficientStock {
                sku: "SHIRT-01".into(),
                requested: 4,
                available: 3
            }
        );
        assert_eq!(inv.quantity_of("SHIRT-01"), Some(3));
        assert_eq!(inv.total_value_cents(), before);
    }

    #[test]
    fn sell_unknown_sku_fails() {
        let mut inv = sample();
        let err = inv.sell("NOPE", 1).unwrap_err();
        assert_eq!(err, InventoryError::UnknownSku { sku: "NOPE".into() });
    }

    #[test]
    fn sell_zero_is_ok() {
        let mut inv = sample();
        inv.sell("APL-01", 0).unwrap();
        assert_eq!(inv.quantity_of("APL-01"), Some(0));
    }

    #[test]
    fn total_value_tracks_restocks_and_sales() {
        let mut inv = sample();
        inv.restock("TV-01", 2).unwrap(); // 100_000
        inv.restock("APL-01", 100).unwrap(); // 5_000
        inv.restock("SHIRT-01", 4).unwrap(); // 6_000
        assert_eq!(inv.total_value_cents(), 111_000);
        inv.sell("TV-01", 1).unwrap();
        inv.sell("APL-01", 100).unwrap();
        assert_eq!(inv.total_value_cents(), 56_000);
    }

    #[test]
    fn count_in_counts_items_not_units() {
        let mut inv = sample();
        inv.add("RADIO-01", "Radio", 2_000, Category::Electronics).unwrap();
        inv.restock("TV-01", 50).unwrap();
        assert_eq!(inv.count_in(Category::Electronics), 2);
        assert_eq!(inv.count_in(Category::Grocery), 1);
        assert_eq!(inv.count_in(Category::Clothing), 1);
    }

    #[test]
    fn errors_have_readable_messages() {
        let err = InventoryError::InsufficientStock {
            sku: "A".into(),
            requested: 5,
            available: 2,
        };
        assert_eq!(err.to_string(), "cannot sell 5 of SKU \"A\": only 2 in stock");
        let boxed: Box<dyn Error> = Box::new(err);
        assert!(!boxed.to_string().is_empty());
    }
}
