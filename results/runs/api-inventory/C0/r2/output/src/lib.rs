//! Shop inventory tracking.
//!
//! ```
//! use stockroom::{Category, Inventory, InventoryError};
//!
//! let mut inv = Inventory::new();
//! inv.add("TV-01", "Television", 49_999, Category::Electronics)?;
//! inv.restock("TV-01", 3)?;
//! inv.sell("TV-01", 1)?;
//! assert_eq!(inv.quantity_of("TV-01"), Some(2));
//! assert_eq!(inv.total_value_cents(), 99_998);
//! # Ok::<(), InventoryError>(())
//! ```

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

/// The category an item belongs to.
///
/// This enum is `#[non_exhaustive]`: more categories will be added in future
/// releases, so `match` expressions outside this crate must include a
/// wildcard arm.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Electronics,
    Grocery,
    Clothing,
}

/// A single inventory item.
///
/// Fields are read through accessor methods; items can only be modified
/// through [`Inventory`].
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

/// Errors returned by [`Inventory`] operations.
///
/// Whenever an operation returns an error, the inventory is left unchanged.
///
/// This enum is `#[non_exhaustive]`: new error cases may be added in future
/// releases.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InventoryError {
    /// [`Inventory::add`] was called with a SKU that is already registered.
    DuplicateSku { sku: String },
    /// The SKU is not registered in the inventory.
    UnknownSku { sku: String },
    /// [`Inventory::sell`] asked for more units than are in stock.
    InsufficientStock {
        sku: String,
        requested: u32,
        available: u32,
    },
    /// [`Inventory::restock`] would push the quantity past `u32::MAX`.
    QuantityOverflow {
        sku: String,
        current: u32,
        added: u32,
    },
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
            Self::QuantityOverflow {
                sku,
                current,
                added,
            } => write!(
                f,
                "restocking SKU {sku:?} by {added} would overflow its quantity of {current}"
            ),
        }
    }
}

impl Error for InventoryError {}

/// A shop's inventory, keyed by SKU.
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
    /// Returns [`InventoryError::DuplicateSku`] if `sku` is already registered.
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

    /// Increases an item's quantity by `quantity`.
    ///
    /// # Errors
    ///
    /// Returns [`InventoryError::UnknownSku`] if `sku` is not registered, or
    /// [`InventoryError::QuantityOverflow`] if the new quantity would exceed
    /// `u32::MAX`. The inventory is unchanged on error.
    pub fn restock(&mut self, sku: &str, quantity: u32) -> Result<(), InventoryError> {
        let item = self.item_mut(sku)?;
        item.quantity = item.quantity.checked_add(quantity).ok_or_else(|| {
            InventoryError::QuantityOverflow {
                sku: sku.to_owned(),
                current: item.quantity,
                added: quantity,
            }
        })?;
        Ok(())
    }

    /// Decreases an item's quantity by `quantity`.
    ///
    /// # Errors
    ///
    /// Returns [`InventoryError::UnknownSku`] if `sku` is not registered, or
    /// [`InventoryError::InsufficientStock`] if fewer than `quantity` units are
    /// in stock. The inventory is unchanged on error.
    pub fn sell(&mut self, sku: &str, quantity: u32) -> Result<(), InventoryError> {
        let item = self.item_mut(sku)?;
        item.quantity = item.quantity.checked_sub(quantity).ok_or_else(|| {
            InventoryError::InsufficientStock {
                sku: sku.to_owned(),
                requested: quantity,
                available: item.quantity,
            }
        })?;
        Ok(())
    }

    /// Returns the item registered under `sku`, if any.
    pub fn get(&self, sku: &str) -> Option<&Item> {
        self.items.get(sku)
    }

    /// Returns the quantity in stock for `sku`, or `None` if it is not registered.
    pub fn quantity_of(&self, sku: &str) -> Option<u32> {
        self.get(sku).map(Item::quantity)
    }

    /// Returns the sum of price × quantity over all items, in cents.
    ///
    /// The result saturates at `u64::MAX` rather than overflowing.
    pub fn total_value_cents(&self) -> u64 {
        self.items.values().fold(0u64, |total, item| {
            total.saturating_add(item.price_cents.saturating_mul(u64::from(item.quantity)))
        })
    }

    /// Returns the number of distinct items (SKUs) in `category`,
    /// regardless of their stock level.
    pub fn count_in(&self, category: Category) -> usize {
        self.items
            .values()
            .filter(|item| item.category == category)
            .count()
    }

    fn item_mut(&mut self, sku: &str) -> Result<&mut Item, InventoryError> {
        self.items
            .get_mut(sku)
            .ok_or_else(|| InventoryError::UnknownSku {
                sku: sku.to_owned(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Inventory {
        let mut inv = Inventory::new();
        inv.add("TV-01", "Television", 50_000, Category::Electronics)
            .unwrap();
        inv.add("APL-01", "Apple", 50, Category::Grocery).unwrap();
        inv.add("TS-01", "T-Shirt", 1_500, Category::Clothing)
            .unwrap();
        inv.add("PH-01", "Phone", 80_000, Category::Electronics)
            .unwrap();
        inv
    }

    #[test]
    fn new_inventory_is_empty() {
        let inv = Inventory::new();
        assert_eq!(inv.total_value_cents(), 0);
        assert_eq!(inv.count_in(Category::Electronics), 0);
        assert_eq!(inv.quantity_of("anything"), None);
        assert!(inv.get("anything").is_none());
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
    fn add_accepts_owned_strings() {
        let mut inv = Inventory::new();
        inv.add(
            String::from("X"),
            String::from("Thing"),
            1,
            Category::Grocery,
        )
        .unwrap();
        assert_eq!(inv.get("X").unwrap().name(), "Thing");
    }

    #[test]
    fn add_duplicate_sku_fails_and_keeps_original() {
        let mut inv = sample();
        inv.restock("TV-01", 2).unwrap();
        let err = inv.add("TV-01", "Other", 1, Category::Grocery).unwrap_err();
        assert_eq!(
            err,
            InventoryError::DuplicateSku {
                sku: "TV-01".into()
            }
        );
        let item = inv.get("TV-01").unwrap();
        assert_eq!(item.name(), "Television");
        assert_eq!(item.price_cents(), 50_000);
        assert_eq!(item.quantity(), 2);
        assert_eq!(item.category(), Category::Electronics);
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
    fn restock_overflow_fails_and_changes_nothing() {
        let mut inv = sample();
        inv.restock("APL-01", u32::MAX - 1).unwrap();
        let err = inv.restock("APL-01", 2).unwrap_err();
        assert_eq!(
            err,
            InventoryError::QuantityOverflow {
                sku: "APL-01".into(),
                current: u32::MAX - 1,
                added: 2,
            }
        );
        assert_eq!(inv.quantity_of("APL-01"), Some(u32::MAX - 1));
        inv.restock("APL-01", 1).unwrap();
        assert_eq!(inv.quantity_of("APL-01"), Some(u32::MAX));
    }

    #[test]
    fn sell_decreases_quantity() {
        let mut inv = sample();
        inv.restock("TS-01", 10).unwrap();
        inv.sell("TS-01", 3).unwrap();
        assert_eq!(inv.quantity_of("TS-01"), Some(7));
        inv.sell("TS-01", 7).unwrap();
        assert_eq!(inv.quantity_of("TS-01"), Some(0));
    }

    #[test]
    fn sell_more_than_stock_fails_and_changes_nothing() {
        let mut inv = sample();
        inv.restock("TS-01", 4).unwrap();
        let before = inv.clone();
        let err = inv.sell("TS-01", 5).unwrap_err();
        assert_eq!(
            err,
            InventoryError::InsufficientStock {
                sku: "TS-01".into(),
                requested: 5,
                available: 4,
            }
        );
        assert_eq!(inv.quantity_of("TS-01"), Some(4));
        assert_eq!(inv.items, before.items);
    }

    #[test]
    fn sell_from_empty_stock_fails() {
        let mut inv = sample();
        assert!(matches!(
            inv.sell("TV-01", 1),
            Err(InventoryError::InsufficientStock { available: 0, .. })
        ));
        assert_eq!(inv.quantity_of("TV-01"), Some(0));
    }

    #[test]
    fn sell_unknown_sku_fails_and_changes_nothing() {
        let mut inv = sample();
        inv.restock("TV-01", 1).unwrap();
        let before = inv.clone();
        let err = inv.sell("NOPE", 1).unwrap_err();
        assert_eq!(err, InventoryError::UnknownSku { sku: "NOPE".into() });
        assert_eq!(inv.items, before.items);
    }

    #[test]
    fn total_value_sums_price_times_quantity() {
        let mut inv = sample();
        inv.restock("TV-01", 2).unwrap(); // 100_000
        inv.restock("APL-01", 30).unwrap(); // 1_500
        inv.restock("TS-01", 3).unwrap(); // 4_500
        // PH-01 has quantity 0 and contributes nothing.
        assert_eq!(inv.total_value_cents(), 106_000);
        inv.sell("TV-01", 1).unwrap();
        assert_eq!(inv.total_value_cents(), 56_000);
    }

    #[test]
    fn total_value_saturates_instead_of_overflowing() {
        let mut inv = Inventory::new();
        inv.add("GOLD", "Gold bar", u64::MAX, Category::Grocery)
            .unwrap();
        inv.restock("GOLD", 2).unwrap();
        assert_eq!(inv.total_value_cents(), u64::MAX);
    }

    #[test]
    fn count_in_counts_items_per_category() {
        let mut inv = sample();
        assert_eq!(inv.count_in(Category::Electronics), 2);
        assert_eq!(inv.count_in(Category::Grocery), 1);
        assert_eq!(inv.count_in(Category::Clothing), 1);
        inv.add("JN-01", "Jeans", 4_000, Category::Clothing)
            .unwrap();
        assert_eq!(inv.count_in(Category::Clothing), 2);
    }

    #[test]
    fn errors_have_readable_messages() {
        let err = InventoryError::InsufficientStock {
            sku: "A".into(),
            requested: 3,
            available: 1,
        };
        assert_eq!(
            err.to_string(),
            "cannot sell 3 of SKU \"A\": only 1 in stock"
        );
        let boxed: Box<dyn Error> = Box::new(err);
        assert!(!boxed.to_string().is_empty());
    }
}
