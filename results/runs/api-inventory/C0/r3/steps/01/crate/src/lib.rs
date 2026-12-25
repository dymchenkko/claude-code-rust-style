//! Shop inventory tracking.
//!
//! ```
//! use stockroom::{Category, Inventory};
//!
//! let mut inv = Inventory::new();
//! inv.add("TV-01", "42\" Television", 29_999, Category::Electronics)?;
//! inv.restock("TV-01", 5)?;
//! inv.sell("TV-01", 2)?;
//! assert_eq!(inv.quantity_of("TV-01"), Some(3));
//! assert_eq!(inv.total_value_cents(), 3 * 29_999);
//! # Ok::<(), stockroom::InventoryError>(())
//! ```

use std::collections::HashMap;
use std::fmt;

/// The category an item belongs to.
///
/// This enum is `#[non_exhaustive]`: more categories will be added in future
/// releases, so downstream `match` expressions must include a wildcard arm.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Electronics,
    Grocery,
    Clothing,
}

/// An item tracked by an [`Inventory`].
///
/// Fields are read through accessors; items can only be modified through
/// the owning [`Inventory`], which keeps quantities consistent.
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
/// This enum is `#[non_exhaustive]` so new failure modes can be added
/// without a breaking change.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InventoryError {
    /// An item with this SKU is already registered.
    DuplicateSku(String),
    /// No item with this SKU exists.
    UnknownSku(String),
    /// A sale requested more units than are in stock.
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
            Self::DuplicateSku(sku) => write!(f, "SKU {sku:?} already exists"),
            Self::UnknownSku(sku) => write!(f, "unknown SKU {sku:?}"),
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

impl std::error::Error for InventoryError {}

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
    /// Fails with [`InventoryError::DuplicateSku`] if the SKU already exists;
    /// the existing item is left untouched.
    pub fn add(
        &mut self,
        sku: impl Into<String>,
        name: impl Into<String>,
        price_cents: u64,
        category: Category,
    ) -> Result<(), InventoryError> {
        use std::collections::hash_map::Entry;
        let sku = sku.into();
        match self.items.entry(sku) {
            Entry::Occupied(e) => Err(InventoryError::DuplicateSku(e.key().clone())),
            Entry::Vacant(e) => {
                let sku = e.key().clone();
                e.insert(Item {
                    sku,
                    name: name.into(),
                    price_cents,
                    quantity: 0,
                    category,
                });
                Ok(())
            }
        }
    }

    /// Increases an item's quantity.
    ///
    /// Fails with [`InventoryError::UnknownSku`] if the SKU is not registered, or
    /// [`InventoryError::QuantityOverflow`] if the new quantity would exceed
    /// `u32::MAX`. On failure nothing changes.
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

    /// Decreases an item's quantity.
    ///
    /// Fails with [`InventoryError::UnknownSku`] if the SKU is not registered, or
    /// [`InventoryError::InsufficientStock`] if fewer than `quantity` units are
    /// in stock. On failure nothing changes.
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

    /// Returns the quantity in stock, or `None` if the SKU is not registered.
    pub fn quantity_of(&self, sku: &str) -> Option<u32> {
        self.items.get(sku).map(Item::quantity)
    }

    /// Returns the item with this SKU, if registered.
    pub fn get(&self, sku: &str) -> Option<&Item> {
        self.items.get(sku)
    }

    /// Total stock value: price times quantity, summed over all items.
    ///
    /// Saturates at `u64::MAX` if the true total does not fit in a `u64`.
    /// Use [`checked_total_value_cents`](Self::checked_total_value_cents) to
    /// detect that case.
    pub fn total_value_cents(&self) -> u64 {
        self.checked_total_value_cents().unwrap_or(u64::MAX)
    }

    /// Like [`total_value_cents`](Self::total_value_cents), but returns `None`
    /// instead of saturating if the total overflows a `u64`.
    pub fn checked_total_value_cents(&self) -> Option<u64> {
        self.items.values().try_fold(0u64, |acc, item| {
            item.price_cents
                .checked_mul(u64::from(item.quantity))
                .and_then(|v| acc.checked_add(v))
        })
    }

    /// Number of distinct items (SKUs) registered in `category`,
    /// regardless of their stock quantity.
    pub fn count_in(&self, category: Category) -> usize {
        self.items
            .values()
            .filter(|item| item.category == category)
            .count()
    }

    /// Iterates over all items, in no particular order.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.values()
    }

    /// Number of registered items.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` if no items are registered.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn item_mut(&mut self, sku: &str) -> Result<&mut Item, InventoryError> {
        self.items
            .get_mut(sku)
            .ok_or_else(|| InventoryError::UnknownSku(sku.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Inventory {
        let mut inv = Inventory::new();
        inv.add("E1", "Headphones", 5_000, Category::Electronics)
            .unwrap();
        inv.add("G1", "Apples", 250, Category::Grocery).unwrap();
        inv.add("C1", "T-shirt", 1_500, Category::Clothing).unwrap();
        inv
    }

    #[test]
    fn new_is_empty() {
        let inv = Inventory::new();
        assert!(inv.is_empty());
        assert_eq!(inv.total_value_cents(), 0);
        assert_eq!(inv.count_in(Category::Grocery), 0);
        assert_eq!(inv.quantity_of("X"), None);
        assert!(inv.get("X").is_none());
    }

    #[test]
    fn add_registers_with_zero_quantity() {
        let inv = sample();
        let item = inv.get("E1").unwrap();
        assert_eq!(item.sku(), "E1");
        assert_eq!(item.name(), "Headphones");
        assert_eq!(item.price_cents(), 5_000);
        assert_eq!(item.quantity(), 0);
        assert_eq!(item.category(), Category::Electronics);
        assert_eq!(inv.len(), 3);
    }

    #[test]
    fn add_duplicate_fails_and_keeps_original() {
        let mut inv = sample();
        inv.restock("E1", 4).unwrap();
        let err = inv.add("E1", "Other", 1, Category::Grocery).unwrap_err();
        assert_eq!(err, InventoryError::DuplicateSku("E1".into()));
        let item = inv.get("E1").unwrap();
        assert_eq!(item.name(), "Headphones");
        assert_eq!(item.quantity(), 4);
        assert_eq!(inv.len(), 3);
    }

    #[test]
    fn restock_increases_quantity() {
        let mut inv = sample();
        inv.restock("G1", 10).unwrap();
        inv.restock("G1", 5).unwrap();
        assert_eq!(inv.quantity_of("G1"), Some(15));
    }

    #[test]
    fn restock_unknown_fails() {
        let mut inv = sample();
        assert_eq!(
            inv.restock("nope", 1),
            Err(InventoryError::UnknownSku("nope".into()))
        );
        assert_eq!(inv.len(), 3);
    }

    #[test]
    fn restock_overflow_fails_and_changes_nothing() {
        let mut inv = sample();
        inv.restock("G1", u32::MAX - 1).unwrap();
        let err = inv.restock("G1", 2).unwrap_err();
        assert!(matches!(err, InventoryError::QuantityOverflow { .. }));
        assert_eq!(inv.quantity_of("G1"), Some(u32::MAX - 1));
        inv.restock("G1", 1).unwrap();
        assert_eq!(inv.quantity_of("G1"), Some(u32::MAX));
    }

    #[test]
    fn sell_decreases_quantity() {
        let mut inv = sample();
        inv.restock("C1", 10).unwrap();
        inv.sell("C1", 3).unwrap();
        assert_eq!(inv.quantity_of("C1"), Some(7));
        inv.sell("C1", 7).unwrap();
        assert_eq!(inv.quantity_of("C1"), Some(0));
    }

    #[test]
    fn sell_more_than_stock_fails_and_changes_nothing() {
        let mut inv = sample();
        inv.restock("C1", 2).unwrap();
        assert_eq!(
            inv.sell("C1", 3),
            Err(InventoryError::InsufficientStock {
                sku: "C1".into(),
                requested: 3,
                available: 2
            })
        );
        assert_eq!(inv.quantity_of("C1"), Some(2));
    }

    #[test]
    fn sell_unknown_fails() {
        let mut inv = sample();
        assert_eq!(
            inv.sell("nope", 1),
            Err(InventoryError::UnknownSku("nope".into()))
        );
    }

    #[test]
    fn total_value_sums_price_times_quantity() {
        let mut inv = sample();
        assert_eq!(inv.total_value_cents(), 0);
        inv.restock("E1", 2).unwrap(); // 10_000
        inv.restock("G1", 4).unwrap(); // 1_000
        inv.restock("C1", 1).unwrap(); // 1_500
        assert_eq!(inv.total_value_cents(), 12_500);
        inv.sell("E1", 1).unwrap();
        assert_eq!(inv.total_value_cents(), 7_500);
        assert_eq!(inv.checked_total_value_cents(), Some(7_500));
    }

    #[test]
    fn total_value_overflow_saturates_and_checked_reports_none() {
        let mut inv = Inventory::new();
        inv.add("BIG", "Huge", u64::MAX / 2, Category::Electronics)
            .unwrap();
        inv.restock("BIG", 3).unwrap();
        assert_eq!(inv.checked_total_value_cents(), None);
        assert_eq!(inv.total_value_cents(), u64::MAX);
    }

    #[test]
    fn count_in_counts_items_per_category() {
        let mut inv = sample();
        inv.add("E2", "Charger", 1_200, Category::Electronics)
            .unwrap();
        assert_eq!(inv.count_in(Category::Electronics), 2);
        assert_eq!(inv.count_in(Category::Grocery), 1);
        assert_eq!(inv.count_in(Category::Clothing), 1);
        // Counts items, not units, and includes out-of-stock items.
        inv.restock("G1", 100).unwrap();
        assert_eq!(inv.count_in(Category::Grocery), 1);
    }

    #[test]
    fn errors_display() {
        let e = InventoryError::InsufficientStock {
            sku: "A".into(),
            requested: 5,
            available: 1,
        };
        assert_eq!(e.to_string(), "cannot sell 5 of SKU \"A\": only 1 in stock");
        let boxed: Box<dyn std::error::Error> = Box::new(e);
        assert!(!boxed.to_string().is_empty());
    }
}
