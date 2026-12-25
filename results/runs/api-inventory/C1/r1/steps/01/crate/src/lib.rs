//! Shop inventory tracking.
//!
//! [`Inventory`] keeps a set of [`Item`]s keyed by SKU. Each item has a name,
//! a unit price in cents, a quantity on hand, and a [`Category`].
//!
//! ```
//! use stockroom::{Category, Inventory};
//!
//! let mut inventory = Inventory::new();
//! inventory.add("TV-01", "Television", 49_900, Category::Electronics)?;
//! inventory.restock("TV-01", 3)?;
//! inventory.sell("TV-01", 1)?;
//!
//! assert_eq!(inventory.quantity_of("TV-01"), Some(2));
//! assert_eq!(inventory.total_value_cents(), 99_800);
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

/// An item tracked by an [`Inventory`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    sku: String,
    name: String,
    price_cents: u64,
    quantity: u32,
    category: Category,
}

impl Item {
    /// Returns the item's stock-keeping unit identifier.
    pub fn sku(&self) -> &str {
        &self.sku
    }

    /// Returns the item's display name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the unit price in cents.
    pub fn price_cents(&self) -> u64 {
        self.price_cents
    }

    /// Returns the quantity currently in stock.
    pub fn quantity(&self) -> u32 {
        self.quantity
    }

    /// Returns the item's category.
    pub fn category(&self) -> Category {
        self.category
    }

    /// Returns the value of the stock on hand, saturating at `u64::MAX`.
    fn value_cents(&self) -> u64 {
        self.price_cents.saturating_mul(u64::from(self.quantity))
    }
}

/// An error returned by a failed [`Inventory`] operation.
///
/// A failed operation leaves the inventory unchanged.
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
    /// A restock would push the quantity past `u32::MAX`.
    QuantityOverflow {
        sku: String,
        current: u32,
        added: u32,
    },
}

impl fmt::Display for InventoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateSku { sku } => {
                write!(f, "an item with SKU {sku:?} already exists")
            }
            Self::UnknownSku { sku } => write!(f, "no item with SKU {sku:?}"),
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
#[derive(Clone, Debug, Default)]
pub struct Inventory {
    items: HashMap<String, Item>,
}

impl Inventory {
    /// Creates an empty inventory.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new item with a quantity of zero.
    ///
    /// # Errors
    ///
    /// Returns [`InventoryError::DuplicateSku`] if `sku` is already
    /// registered.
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

    /// Increases the quantity of `sku` by `quantity`.
    ///
    /// # Errors
    ///
    /// Returns [`InventoryError::UnknownSku`] if `sku` is not registered, or
    /// [`InventoryError::QuantityOverflow`] if the new quantity would exceed
    /// `u32::MAX`.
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

    /// Decreases the quantity of `sku` by `quantity`.
    ///
    /// # Errors
    ///
    /// Returns [`InventoryError::UnknownSku`] if `sku` is not registered, or
    /// [`InventoryError::InsufficientStock`] if fewer than `quantity` units
    /// are in stock. The inventory is unchanged on error.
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

    /// Returns the quantity in stock for `sku`, or `None` if it is not
    /// registered.
    pub fn quantity_of(&self, sku: &str) -> Option<u32> {
        self.get(sku).map(Item::quantity)
    }

    /// Returns the total value of all stock (price times quantity, summed
    /// over all items), in cents.
    ///
    /// The result saturates at `u64::MAX` rather than overflowing.
    pub fn total_value_cents(&self) -> u64 {
        self.items
            .values()
            .map(Item::value_cents)
            .fold(0, u64::saturating_add)
    }

    /// Returns the number of distinct items registered in `category`,
    /// regardless of their quantity in stock.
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
            .add("TV-01", "Television", 50_000, Category::Electronics)
            .unwrap();
        inventory
            .add("MILK", "Milk 1L", 199, Category::Grocery)
            .unwrap();
        inventory
            .add("TEE-M", "T-shirt (M)", 1_500, Category::Clothing)
            .unwrap();
        inventory
    }

    #[test]
    fn new_inventory_is_empty() {
        let inventory = Inventory::new();
        assert_eq!(inventory.total_value_cents(), 0);
        assert_eq!(inventory.count_in(Category::Electronics), 0);
        assert_eq!(inventory.quantity_of("TV-01"), None);
        assert!(inventory.get("TV-01").is_none());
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
    }

    #[test]
    fn add_accepts_owned_strings() {
        let mut inventory = Inventory::new();
        let sku = String::from("SOCKS");
        inventory
            .add(sku.clone(), String::from("Socks"), 300, Category::Clothing)
            .unwrap();
        assert_eq!(inventory.quantity_of(&sku), Some(0));
    }

    #[test]
    fn add_duplicate_sku_fails_and_keeps_original() {
        let mut inventory = sample();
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
        assert_eq!(item.category(), Category::Electronics);
    }

    #[test]
    fn restock_increases_quantity() {
        let mut inventory = sample();
        inventory.restock("MILK", 10).unwrap();
        inventory.restock("MILK", 5).unwrap();
        assert_eq!(inventory.quantity_of("MILK"), Some(15));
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
    fn restock_overflow_fails_and_changes_nothing() {
        let mut inventory = sample();
        inventory.restock("MILK", u32::MAX).unwrap();
        assert_eq!(
            inventory.restock("MILK", 1),
            Err(InventoryError::QuantityOverflow {
                sku: "MILK".into(),
                current: u32::MAX,
                added: 1,
            })
        );
        assert_eq!(inventory.quantity_of("MILK"), Some(u32::MAX));
    }

    #[test]
    fn sell_decreases_quantity() {
        let mut inventory = sample();
        inventory.restock("TEE-M", 10).unwrap();
        inventory.sell("TEE-M", 4).unwrap();
        assert_eq!(inventory.quantity_of("TEE-M"), Some(6));
        inventory.sell("TEE-M", 6).unwrap();
        assert_eq!(inventory.quantity_of("TEE-M"), Some(0));
    }

    #[test]
    fn sell_more_than_stock_fails_and_changes_nothing() {
        let mut inventory = sample();
        inventory.restock("TEE-M", 3).unwrap();
        assert_eq!(
            inventory.sell("TEE-M", 4),
            Err(InventoryError::InsufficientStock {
                sku: "TEE-M".into(),
                requested: 4,
                available: 3,
            })
        );
        assert_eq!(inventory.quantity_of("TEE-M"), Some(3));
    }

    #[test]
    fn sell_unknown_sku_fails_and_changes_nothing() {
        let mut inventory = sample();
        inventory.restock("MILK", 2).unwrap();
        let before = inventory.total_value_cents();
        assert_eq!(
            inventory.sell("NOPE", 1),
            Err(InventoryError::UnknownSku { sku: "NOPE".into() })
        );
        assert_eq!(inventory.total_value_cents(), before);
    }

    #[test]
    fn total_value_sums_price_times_quantity() {
        let mut inventory = sample();
        inventory.restock("TV-01", 2).unwrap();
        inventory.restock("MILK", 10).unwrap();
        // TEE-M has zero stock and contributes nothing.
        assert_eq!(inventory.total_value_cents(), 2 * 50_000 + 10 * 199);
    }

    #[test]
    fn total_value_saturates_instead_of_overflowing() {
        let mut inventory = Inventory::new();
        inventory
            .add("A", "Expensive", u64::MAX, Category::Electronics)
            .unwrap();
        inventory
            .add("B", "Also expensive", u64::MAX / 2, Category::Electronics)
            .unwrap();
        inventory.restock("A", 2).unwrap();
        inventory.restock("B", 1).unwrap();
        assert_eq!(inventory.total_value_cents(), u64::MAX);
    }

    #[test]
    fn count_in_counts_items_per_category() {
        let mut inventory = sample();
        inventory
            .add("RADIO", "Radio", 2_000, Category::Electronics)
            .unwrap();
        assert_eq!(inventory.count_in(Category::Electronics), 2);
        assert_eq!(inventory.count_in(Category::Grocery), 1);
        assert_eq!(inventory.count_in(Category::Clothing), 1);
    }

    #[test]
    fn errors_have_readable_messages() {
        let err = InventoryError::InsufficientStock {
            sku: "MILK".into(),
            requested: 5,
            available: 2,
        };
        assert_eq!(
            err.to_string(),
            "cannot sell 5 of SKU \"MILK\": only 2 in stock"
        );
    }
}
