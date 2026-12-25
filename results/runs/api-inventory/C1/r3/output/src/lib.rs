//! Shop inventory tracking.
//!
//! An [`Inventory`] holds [`Item`]s keyed by SKU. Items are registered with
//! [`Inventory::add`], and their stock levels change through
//! [`Inventory::restock`] and [`Inventory::sell`]. Every operation that can
//! fail returns an [`InventoryError`], and a failed operation leaves the
//! inventory unchanged.
//!
//! ```
//! use stockroom::{Category, Inventory};
//!
//! let mut inventory = Inventory::new();
//! inventory.add("TV-001", "Television", 49_999, Category::Electronics)?;
//! inventory.restock("TV-001", 3)?;
//! inventory.sell("TV-001", 1)?;
//!
//! assert_eq!(inventory.quantity_of("TV-001"), Some(2));
//! assert_eq!(inventory.total_value_cents(), 99_998);
//! # Ok::<(), stockroom::InventoryError>(())
//! ```

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

/// The category an item belongs to.
///
/// More categories will be added in future releases, so this enum is
/// `#[non_exhaustive]`: `match` expressions outside this crate must include a
/// wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Category {
    /// Electronic goods.
    Electronics,
    /// Food and household groceries.
    Grocery,
    /// Apparel.
    Clothing,
}

/// A single stock-keeping unit tracked by an [`Inventory`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    sku: String,
    name: String,
    price_cents: u64,
    quantity: u32,
    category: Category,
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

    /// Returns the number of units in stock.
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

/// An error returned by a failed [`Inventory`] operation.
///
/// New variants may be added in future releases.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum InventoryError {
    /// An item with this SKU is already registered.
    DuplicateSku {
        /// The SKU that was already present.
        sku: String,
    },
    /// No item with this SKU is registered.
    UnknownSku {
        /// The SKU that was not found.
        sku: String,
    },
    /// A sale asked for more units than are in stock.
    InsufficientStock {
        /// The SKU being sold.
        sku: String,
        /// The number of units requested.
        requested: u32,
        /// The number of units in stock.
        available: u32,
    },
    /// A restock would push the quantity above [`u32::MAX`].
    QuantityOverflow {
        /// The SKU being restocked.
        sku: String,
        /// The number of units in stock.
        current: u32,
        /// The number of units that were to be added.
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
                "cannot restock {added} of SKU {sku:?}: quantity {current} would overflow"
            ),
        }
    }
}

impl Error for InventoryError {}

/// A collection of items keyed by SKU.
#[derive(Debug, Clone, Default)]
pub struct Inventory {
    items: HashMap<String, Item>,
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
    /// already registered. The existing item is left untouched.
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

    /// Adds `quantity` units to the stock of the item with `sku`.
    ///
    /// # Errors
    ///
    /// Returns [`InventoryError::UnknownSku`] if no item has `sku`, or
    /// [`InventoryError::QuantityOverflow`] if the new quantity would exceed
    /// [`u32::MAX`]. On error the inventory is unchanged.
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

    /// Removes `quantity` units from the stock of the item with `sku`.
    ///
    /// # Errors
    ///
    /// Returns [`InventoryError::UnknownSku`] if no item has `sku`, or
    /// [`InventoryError::InsufficientStock`] if fewer than `quantity` units
    /// are in stock. On error the inventory is unchanged.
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

    /// Returns the item with `sku`, or `None` if it is not registered.
    #[must_use]
    pub fn get(&self, sku: &str) -> Option<&Item> {
        self.items.get(sku)
    }

    /// Returns the quantity in stock of the item with `sku`, or `None` if it
    /// is not registered.
    #[must_use]
    pub fn quantity_of(&self, sku: &str) -> Option<u32> {
        self.get(sku).map(Item::quantity)
    }

    /// Returns the total value of all stock in cents: the sum of price times
    /// quantity over every item.
    ///
    /// The result saturates at [`u64::MAX`] rather than overflowing.
    #[must_use]
    pub fn total_value_cents(&self) -> u64 {
        self.items
            .values()
            .map(|item| item.price_cents.saturating_mul(u64::from(item.quantity)))
            .fold(0, u64::saturating_add)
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
        let mut inventory = Inventory::new();
        inventory
            .add("TV-1", "Television", 50_000, Category::Electronics)
            .unwrap();
        inventory
            .add("APL-1", "Apple", 50, Category::Grocery)
            .unwrap();
        inventory
            .add("TSH-1", "T-shirt", 1_500, Category::Clothing)
            .unwrap();
        inventory
    }

    #[test]
    fn new_inventory_is_empty() {
        let inventory = Inventory::new();
        assert_eq!(inventory.total_value_cents(), 0);
        assert_eq!(inventory.count_in(Category::Electronics), 0);
        assert_eq!(inventory.quantity_of("TV-1"), None);
        assert!(inventory.get("TV-1").is_none());
    }

    #[test]
    fn add_registers_item_with_zero_quantity() {
        let inventory = sample();
        let item = inventory.get("TV-1").unwrap();
        assert_eq!(item.sku(), "TV-1");
        assert_eq!(item.name(), "Television");
        assert_eq!(item.price_cents(), 50_000);
        assert_eq!(item.quantity(), 0);
        assert_eq!(item.category(), Category::Electronics);
    }

    #[test]
    fn add_duplicate_sku_fails_and_keeps_original() {
        let mut inventory = sample();
        inventory.restock("TV-1", 2).unwrap();

        let err = inventory
            .add("TV-1", "Other", 1, Category::Grocery)
            .unwrap_err();

        assert_eq!(
            err,
            InventoryError::DuplicateSku {
                sku: "TV-1".to_owned()
            }
        );
        let item = inventory.get("TV-1").unwrap();
        assert_eq!(item.name(), "Television");
        assert_eq!(item.quantity(), 2);
        assert_eq!(inventory.count_in(Category::Grocery), 1);
    }

    #[test]
    fn add_accepts_owned_strings() {
        let mut inventory = Inventory::new();
        inventory
            .add(
                String::from("X"),
                String::from("Thing"),
                1,
                Category::Grocery,
            )
            .unwrap();
        assert_eq!(inventory.quantity_of("X"), Some(0));
    }

    #[test]
    fn restock_increases_quantity() {
        let mut inventory = sample();
        inventory.restock("APL-1", 10).unwrap();
        inventory.restock("APL-1", 5).unwrap();
        assert_eq!(inventory.quantity_of("APL-1"), Some(15));
    }

    #[test]
    fn restock_unknown_sku_fails() {
        let mut inventory = sample();
        assert_eq!(
            inventory.restock("NOPE", 1),
            Err(InventoryError::UnknownSku {
                sku: "NOPE".to_owned()
            })
        );
    }

    #[test]
    fn restock_overflow_fails_and_changes_nothing() {
        let mut inventory = sample();
        inventory.restock("APL-1", u32::MAX - 1).unwrap();

        assert_eq!(
            inventory.restock("APL-1", 2),
            Err(InventoryError::QuantityOverflow {
                sku: "APL-1".to_owned(),
                current: u32::MAX - 1,
                added: 2,
            })
        );
        assert_eq!(inventory.quantity_of("APL-1"), Some(u32::MAX - 1));
    }

    #[test]
    fn sell_decreases_quantity() {
        let mut inventory = sample();
        inventory.restock("TSH-1", 10).unwrap();
        inventory.sell("TSH-1", 4).unwrap();
        assert_eq!(inventory.quantity_of("TSH-1"), Some(6));
    }

    #[test]
    fn sell_entire_stock_leaves_zero() {
        let mut inventory = sample();
        inventory.restock("TSH-1", 3).unwrap();
        inventory.sell("TSH-1", 3).unwrap();
        assert_eq!(inventory.quantity_of("TSH-1"), Some(0));
    }

    #[test]
    fn sell_more_than_in_stock_fails_and_changes_nothing() {
        let mut inventory = sample();
        inventory.restock("TSH-1", 3).unwrap();

        assert_eq!(
            inventory.sell("TSH-1", 4),
            Err(InventoryError::InsufficientStock {
                sku: "TSH-1".to_owned(),
                requested: 4,
                available: 3,
            })
        );
        assert_eq!(inventory.quantity_of("TSH-1"), Some(3));
    }

    #[test]
    fn sell_unknown_sku_fails_and_changes_nothing() {
        let mut inventory = sample();
        inventory.restock("TSH-1", 3).unwrap();
        let before = inventory.clone();

        assert_eq!(
            inventory.sell("NOPE", 1),
            Err(InventoryError::UnknownSku {
                sku: "NOPE".to_owned()
            })
        );
        assert_eq!(inventory.items, before.items);
    }

    #[test]
    fn total_value_sums_price_times_quantity() {
        let mut inventory = sample();
        inventory.restock("TV-1", 2).unwrap();
        inventory.restock("APL-1", 30).unwrap();
        // TSH-1 has zero stock and contributes nothing.
        assert_eq!(inventory.total_value_cents(), 2 * 50_000 + 30 * 50);
    }

    #[test]
    fn total_value_saturates_instead_of_overflowing() {
        let mut inventory = Inventory::new();
        inventory
            .add("GOLD", "Gold bar", u64::MAX / 2, Category::Grocery)
            .unwrap();
        inventory.restock("GOLD", 3).unwrap();
        assert_eq!(inventory.total_value_cents(), u64::MAX);
    }

    #[test]
    fn count_in_counts_items_per_category() {
        let mut inventory = sample();
        inventory
            .add("LAP-1", "Laptop", 120_000, Category::Electronics)
            .unwrap();
        assert_eq!(inventory.count_in(Category::Electronics), 2);
        assert_eq!(inventory.count_in(Category::Grocery), 1);
        assert_eq!(inventory.count_in(Category::Clothing), 1);
    }

    #[test]
    fn errors_have_readable_messages() {
        let err = InventoryError::InsufficientStock {
            sku: "TSH-1".to_owned(),
            requested: 4,
            available: 3,
        };
        assert_eq!(
            err.to_string(),
            "cannot sell 4 of SKU \"TSH-1\": only 3 in stock"
        );
    }
}
