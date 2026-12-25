//! Shop inventory tracking.
//!
//! [`Inventory`] keeps a set of [`Item`]s keyed by SKU and tracks how many of
//! each are in stock. All operations that can fail return a [`Result`] with an
//! [`InventoryError`] describing what went wrong; a failed operation never
//! modifies the inventory.
//!
//! ```
//! use stockroom::{Category, Inventory};
//!
//! let mut inventory = Inventory::new();
//! inventory.add("TV-01", "Television", 49_999, Category::Electronics)?;
//! inventory.restock("TV-01", 3)?;
//! inventory.sell("TV-01", 1)?;
//! assert_eq!(inventory.quantity_of("TV-01"), Some(2));
//! assert_eq!(inventory.total_value_cents(), 99_998);
//! # Ok::<(), stockroom::InventoryError>(())
//! ```

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

/// The category an item belongs to.
///
/// More categories will be added in future releases, so this enum is
/// `#[non_exhaustive]`: code outside this crate that matches on it must
/// include a wildcard arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Category {
    Electronics,
    Grocery,
    Clothing,
}

/// An item registered in an [`Inventory`].
///
/// Fields are read through accessor methods; items can only be modified
/// through the owning [`Inventory`], which keeps its invariants intact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    sku: String,
    name: String,
    price_cents: u64,
    quantity: u32,
    category: Category,
}

impl Item {
    /// Returns the item's stock-keeping unit.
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

    /// Returns the value of this item's stock (price times quantity), or
    /// `None` if it does not fit in a `u64`.
    fn stock_value_cents(&self) -> Option<u64> {
        self.price_cents.checked_mul(u64::from(self.quantity))
    }
}

/// Errors returned by [`Inventory`] operations.
///
/// This enum is `#[non_exhaustive]`; new variants may be added in future
/// releases.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InventoryError {
    /// An item with this SKU is already registered.
    DuplicateSku { sku: String },
    /// No item with this SKU is registered.
    UnknownSku { sku: String },
    /// A sale asked for more units than are in stock.
    InsufficientStock {
        sku: String,
        requested: u32,
        available: u32,
    },
    /// A restock would push the item's quantity above `u32::MAX`.
    QuantityOverflow { sku: String },
    /// A restock would push the inventory's total value above `u64::MAX`
    /// cents, which [`Inventory::total_value_cents`] could not report.
    ValueOverflow { sku: String },
}

impl fmt::Display for InventoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateSku { sku } => write!(f, "SKU {sku:?} already exists"),
            Self::UnknownSku { sku } => write!(f, "unknown SKU {sku:?}"),
            Self::InsufficientStock {
                sku,
                requested,
                available,
            } => write!(
                f,
                "cannot sell {requested} of SKU {sku:?}: only {available} in stock"
            ),
            Self::QuantityOverflow { sku } => {
                write!(f, "restocking SKU {sku:?} would overflow its quantity")
            }
            Self::ValueOverflow { sku } => write!(
                f,
                "restocking SKU {sku:?} would overflow the inventory's total value"
            ),
        }
    }
}

impl Error for InventoryError {}

/// A shop's inventory: a collection of items keyed by SKU.
#[derive(Clone, Debug, Default)]
pub struct Inventory {
    items: HashMap<String, Item>,
    /// Sum of price times quantity over all items. Restocks that would
    /// overflow this are rejected, so it is always exact.
    total_value_cents: u64,
}

impl Inventory {
    /// Creates an empty inventory.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new item with a quantity of zero.
    ///
    /// # Errors
    ///
    /// Returns [`InventoryError::DuplicateSku`] if an item with `sku` is
    /// already registered.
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

    /// Adds `quantity` units of the item with `sku` to stock.
    ///
    /// # Errors
    ///
    /// - [`InventoryError::UnknownSku`] if no item with `sku` is registered.
    /// - [`InventoryError::QuantityOverflow`] if the new quantity would
    ///   exceed `u32::MAX`.
    /// - [`InventoryError::ValueOverflow`] if the inventory's total value
    ///   would exceed `u64::MAX` cents.
    pub fn restock(&mut self, sku: &str, quantity: u32) -> Result<(), InventoryError> {
        let item = self
            .items
            .get_mut(sku)
            .ok_or_else(|| InventoryError::UnknownSku { sku: sku.into() })?;
        let new_quantity = item
            .quantity
            .checked_add(quantity)
            .ok_or_else(|| InventoryError::QuantityOverflow { sku: sku.into() })?;
        let new_total = item
            .price_cents
            .checked_mul(u64::from(quantity))
            .and_then(|added| self.total_value_cents.checked_add(added))
            .ok_or_else(|| InventoryError::ValueOverflow { sku: sku.into() })?;
        item.quantity = new_quantity;
        self.total_value_cents = new_total;
        Ok(())
    }

    /// Removes `quantity` units of the item with `sku` from stock.
    ///
    /// # Errors
    ///
    /// - [`InventoryError::UnknownSku`] if no item with `sku` is registered.
    /// - [`InventoryError::InsufficientStock`] if fewer than `quantity` units
    ///   are in stock.
    ///
    /// On error the inventory is left unchanged.
    pub fn sell(&mut self, sku: &str, quantity: u32) -> Result<(), InventoryError> {
        let item = self
            .items
            .get_mut(sku)
            .ok_or_else(|| InventoryError::UnknownSku { sku: sku.into() })?;
        let new_quantity = item.quantity.checked_sub(quantity).ok_or_else(|| {
            InventoryError::InsufficientStock {
                sku: sku.into(),
                requested: quantity,
                available: item.quantity,
            }
        })?;
        // Cannot underflow: the removed value is at most the item's own stock
        // value, which is part of the total.
        self.total_value_cents -= item.price_cents * u64::from(quantity);
        item.quantity = new_quantity;
        Ok(())
    }

    /// Returns the item with `sku`, or `None` if it is not registered.
    #[must_use]
    pub fn get(&self, sku: &str) -> Option<&Item> {
        self.items.get(sku)
    }

    /// Returns the quantity in stock of the item with `sku`, or `None` if it
    /// is not registered.
    pub fn quantity_of(&self, sku: &str) -> Option<u32> {
        self.get(sku).map(Item::quantity)
    }

    /// Returns the total value of all stock in cents: each item's price times
    /// its quantity, summed over all items.
    #[must_use]
    pub fn total_value_cents(&self) -> u64 {
        debug_assert_eq!(
            Some(self.total_value_cents),
            self.items
                .values()
                .try_fold(0u64, |sum, item| sum.checked_add(item.stock_value_cents()?)),
        );
        self.total_value_cents
    }

    /// Returns the number of distinct items registered in `category`,
    /// regardless of their stock level.
    #[must_use]
    pub fn count_in(&self, category: Category) -> usize {
        self.items
            .values()
            .filter(|item| item.category == category)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Inventory {
        let mut inventory = Inventory::new();
        inventory
            .add("TV-01", "Television", 50_000, Category::Electronics)
            .unwrap();
        inventory
            .add("APL-01", "Apple", 50, Category::Grocery)
            .unwrap();
        inventory
            .add("TSH-01", "T-shirt", 1_500, Category::Clothing)
            .unwrap();
        inventory
    }

    #[test]
    fn new_inventory_is_empty() {
        let inventory = Inventory::new();
        assert_eq!(inventory.total_value_cents(), 0);
        assert_eq!(inventory.count_in(Category::Electronics), 0);
        assert_eq!(inventory.get("TV-01"), None);
        assert_eq!(inventory.quantity_of("TV-01"), None);
    }

    #[test]
    fn add_registers_item_with_zero_quantity() {
        let inventory = sample();
        let item = inventory.get("TV-01").unwrap();
        assert_eq!(item.sku(), "TV-01");
        assert_eq!(item.name(), "Television");
        assert_eq!(item.price_cents(), 50_000);
        assert_eq!(item.quantity(), 0);
        assert_eq!(item.category(), Category::Electronics);
        assert_eq!(inventory.quantity_of("TV-01"), Some(0));
    }

    #[test]
    fn add_accepts_owned_strings() {
        let mut inventory = Inventory::new();
        let sku = String::from("SKU");
        inventory
            .add(sku.clone(), String::from("Name"), 1, Category::Grocery)
            .unwrap();
        assert!(inventory.get(&sku).is_some());
    }

    #[test]
    fn add_duplicate_sku_fails_and_keeps_original() {
        let mut inventory = sample();
        inventory.restock("TV-01", 2).unwrap();
        let err = inventory
            .add("TV-01", "Other", 1, Category::Grocery)
            .unwrap_err();
        assert_eq!(
            err,
            InventoryError::DuplicateSku {
                sku: "TV-01".into()
            }
        );
        let item = inventory.get("TV-01").unwrap();
        assert_eq!(item.name(), "Television");
        assert_eq!(item.quantity(), 2);
        assert_eq!(inventory.count_in(Category::Grocery), 1);
    }

    #[test]
    fn restock_increases_quantity() {
        let mut inventory = sample();
        inventory.restock("APL-01", 10).unwrap();
        inventory.restock("APL-01", 5).unwrap();
        assert_eq!(inventory.quantity_of("APL-01"), Some(15));
    }

    #[test]
    fn restock_unknown_sku_fails() {
        let mut inventory = sample();
        assert_eq!(
            inventory.restock("NOPE", 1),
            Err(InventoryError::UnknownSku { sku: "NOPE".into() })
        );
    }

    #[test]
    fn restock_quantity_overflow_fails_and_changes_nothing() {
        let mut inventory = sample();
        inventory.restock("APL-01", u32::MAX).unwrap();
        assert_eq!(
            inventory.restock("APL-01", 1),
            Err(InventoryError::QuantityOverflow {
                sku: "APL-01".into()
            })
        );
        assert_eq!(inventory.quantity_of("APL-01"), Some(u32::MAX));
    }

    #[test]
    fn restock_value_overflow_fails_and_changes_nothing() {
        let mut inventory = Inventory::new();
        inventory
            .add("GOLD", "Gold bar", u64::MAX / 2, Category::Electronics)
            .unwrap();
        inventory.restock("GOLD", 2).unwrap();
        assert_eq!(
            inventory.restock("GOLD", 1),
            Err(InventoryError::ValueOverflow { sku: "GOLD".into() })
        );
        assert_eq!(inventory.quantity_of("GOLD"), Some(2));
        assert_eq!(inventory.total_value_cents(), u64::MAX - 1);
    }

    #[test]
    fn sell_decreases_quantity() {
        let mut inventory = sample();
        inventory.restock("TSH-01", 10).unwrap();
        inventory.sell("TSH-01", 4).unwrap();
        assert_eq!(inventory.quantity_of("TSH-01"), Some(6));
        inventory.sell("TSH-01", 6).unwrap();
        assert_eq!(inventory.quantity_of("TSH-01"), Some(0));
    }

    #[test]
    fn sell_more_than_in_stock_fails_and_changes_nothing() {
        let mut inventory = sample();
        inventory.restock("TSH-01", 3).unwrap();
        assert_eq!(
            inventory.sell("TSH-01", 4),
            Err(InventoryError::InsufficientStock {
                sku: "TSH-01".into(),
                requested: 4,
                available: 3,
            })
        );
        assert_eq!(inventory.quantity_of("TSH-01"), Some(3));
        assert_eq!(inventory.total_value_cents(), 4_500);
    }

    #[test]
    fn sell_unknown_sku_fails_and_changes_nothing() {
        let mut inventory = sample();
        inventory.restock("TSH-01", 3).unwrap();
        assert_eq!(
            inventory.sell("NOPE", 1),
            Err(InventoryError::UnknownSku { sku: "NOPE".into() })
        );
        assert_eq!(inventory.total_value_cents(), 4_500);
    }

    #[test]
    fn total_value_sums_price_times_quantity() {
        let mut inventory = sample();
        inventory.restock("TV-01", 2).unwrap();
        inventory.restock("APL-01", 100).unwrap();
        inventory.restock("TSH-01", 3).unwrap();
        assert_eq!(inventory.total_value_cents(), 100_000 + 5_000 + 4_500);
        inventory.sell("APL-01", 40).unwrap();
        assert_eq!(inventory.total_value_cents(), 100_000 + 3_000 + 4_500);
    }

    #[test]
    fn count_in_counts_items_per_category() {
        let mut inventory = sample();
        inventory
            .add("PHN-01", "Phone", 30_000, Category::Electronics)
            .unwrap();
        assert_eq!(inventory.count_in(Category::Electronics), 2);
        assert_eq!(inventory.count_in(Category::Grocery), 1);
        assert_eq!(inventory.count_in(Category::Clothing), 1);
    }

    #[test]
    fn errors_have_readable_messages() {
        let err = InventoryError::InsufficientStock {
            sku: "X".into(),
            requested: 5,
            available: 2,
        };
        assert_eq!(
            err.to_string(),
            "cannot sell 5 of SKU \"X\": only 2 in stock"
        );
    }
}
