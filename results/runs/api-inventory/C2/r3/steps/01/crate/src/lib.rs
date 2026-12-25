//! Shop inventory tracking.
//!
//! An [`Inventory`] holds a set of [`Item`]s, each identified by a unique SKU.
//! Items are registered with [`Inventory::add`] (starting at quantity zero),
//! their stock is changed with [`Inventory::restock`] and [`Inventory::sell`],
//! and the inventory can be queried for quantities, total stock value and
//! per-[`Category`] item counts.
//!
//! Every fallible operation returns a [`Result`] with an [`InventoryError`];
//! a failed operation never modifies the inventory.
//!
//! # Example
//!
//! ```
//! use stockroom::{Category, Inventory};
//!
//! # fn main() -> Result<(), stockroom::InventoryError> {
//! let mut inventory = Inventory::new();
//! inventory.add("TV-55", "55\" Television", 49_900, Category::Electronics)?;
//! inventory.restock("TV-55", 3)?;
//! inventory.sell("TV-55", 1)?;
//!
//! assert_eq!(inventory.quantity_of("TV-55"), Some(2));
//! assert_eq!(inventory.total_value_cents(), 99_800);
//! assert_eq!(inventory.count_in(Category::Electronics), 1);
//! # Ok(())
//! # }
//! ```

use std::backtrace::Backtrace;
use std::collections::HashMap;
use std::fmt;

/// The category an [`Item`] belongs to.
///
/// More categories will be added in future releases, so this enum is
/// `#[non_exhaustive]`: matches on it must include a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Category {
    /// Electronic goods.
    Electronics,
    /// Food and household groceries.
    Grocery,
    /// Apparel and accessories.
    Clothing,
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Electronics => "Electronics",
            Self::Grocery => "Grocery",
            Self::Clothing => "Clothing",
        };
        f.write_str(name)
    }
}

/// A single stock-keeping unit tracked by an [`Inventory`].
///
/// Items are created through [`Inventory::add`] and read through
/// [`Inventory::get`]; their fields are only exposed through accessors so the
/// inventory remains the single place where stock levels change.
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

    /// Returns the value of the item's stock (price times quantity) in cents,
    /// saturating at [`u64::MAX`].
    #[must_use]
    pub fn stock_value_cents(&self) -> u64 {
        self.price_cents.saturating_mul(u64::from(self.quantity))
    }
}

/// A shop's inventory: a collection of [`Item`]s keyed by SKU.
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
    /// Returns an error for which [`InventoryError::is_duplicate_sku`] is true
    /// if an item with the same SKU is already registered. The existing item
    /// is left unchanged.
    pub fn add(
        &mut self,
        sku: impl Into<String>,
        name: impl Into<String>,
        price_cents: u64,
        category: Category,
    ) -> Result<(), InventoryError> {
        let sku = sku.into();
        if self.items.contains_key(&sku) {
            return Err(InventoryError::new(ErrorKind::DuplicateSku, sku));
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

    /// Increases an item's quantity by `quantity` units.
    ///
    /// # Errors
    ///
    /// Returns an error, leaving the inventory unchanged, if
    /// - no item with this SKU exists ([`InventoryError::is_unknown_sku`]), or
    /// - the new quantity would exceed [`u32::MAX`]
    ///   ([`InventoryError::is_quantity_overflow`]).
    pub fn restock(&mut self, sku: &str, quantity: u32) -> Result<(), InventoryError> {
        let item = self.item_mut(sku)?;
        item.quantity = item
            .quantity
            .checked_add(quantity)
            .ok_or_else(|| InventoryError::new(ErrorKind::QuantityOverflow, sku))?;
        Ok(())
    }

    /// Decreases an item's quantity by `quantity` units.
    ///
    /// # Errors
    ///
    /// Returns an error, leaving the inventory unchanged, if
    /// - no item with this SKU exists ([`InventoryError::is_unknown_sku`]), or
    /// - fewer than `quantity` units are in stock
    ///   ([`InventoryError::is_insufficient_stock`]).
    pub fn sell(&mut self, sku: &str, quantity: u32) -> Result<(), InventoryError> {
        let item = self.item_mut(sku)?;
        let available = item.quantity;
        item.quantity = available.checked_sub(quantity).ok_or_else(|| {
            InventoryError::new(
                ErrorKind::InsufficientStock {
                    requested: quantity,
                    available,
                },
                sku,
            )
        })?;
        Ok(())
    }

    /// Returns the item registered under `sku`, if any.
    #[must_use]
    pub fn get(&self, sku: &str) -> Option<&Item> {
        self.items.get(sku)
    }

    /// Returns the quantity in stock for `sku`, or `None` if the SKU is unknown.
    #[must_use]
    pub fn quantity_of(&self, sku: &str) -> Option<u32> {
        self.get(sku).map(Item::quantity)
    }

    /// Returns the total value of all stock in cents: each item's price times
    /// its quantity, summed over all items.
    ///
    /// The result saturates at [`u64::MAX`] rather than overflowing.
    #[must_use]
    pub fn total_value_cents(&self) -> u64 {
        self.items
            .values()
            .map(Item::stock_value_cents)
            .fold(0, u64::saturating_add)
    }

    /// Returns the number of distinct items registered in `category`,
    /// regardless of their quantity.
    #[must_use]
    pub fn count_in(&self, category: Category) -> usize {
        self.items
            .values()
            .filter(|item| item.category == category)
            .count()
    }

    /// Returns the number of distinct items registered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` if no items are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns an iterator over all registered items, in unspecified order.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.values()
    }

    fn item_mut(&mut self, sku: &str) -> Result<&mut Item, InventoryError> {
        self.items
            .get_mut(sku)
            .ok_or_else(|| InventoryError::new(ErrorKind::UnknownSku, sku))
    }
}

/// An error returned by a failed [`Inventory`] operation.
///
/// Use the `is_*` methods to find out what went wrong, and [`sku`](Self::sku)
/// to see which item it concerned.
#[derive(Debug)]
pub struct InventoryError {
    kind: ErrorKind,
    sku: String,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    DuplicateSku,
    UnknownSku,
    InsufficientStock { requested: u32, available: u32 },
    QuantityOverflow,
}

impl InventoryError {
    fn new(kind: ErrorKind, sku: impl Into<String>) -> Self {
        Self {
            kind,
            sku: sku.into(),
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the SKU the failed operation was called with.
    #[must_use]
    pub fn sku(&self) -> &str {
        &self.sku
    }

    /// Returns `true` if an item with this SKU was already registered.
    #[must_use]
    pub fn is_duplicate_sku(&self) -> bool {
        matches!(self.kind, ErrorKind::DuplicateSku)
    }

    /// Returns `true` if no item with this SKU is registered.
    #[must_use]
    pub fn is_unknown_sku(&self) -> bool {
        matches!(self.kind, ErrorKind::UnknownSku)
    }

    /// Returns `true` if a sale requested more units than were in stock.
    #[must_use]
    pub fn is_insufficient_stock(&self) -> bool {
        matches!(self.kind, ErrorKind::InsufficientStock { .. })
    }

    /// Returns `true` if a restock would have pushed the quantity past
    /// [`u32::MAX`].
    #[must_use]
    pub fn is_quantity_overflow(&self) -> bool {
        matches!(self.kind, ErrorKind::QuantityOverflow)
    }

    /// For an insufficient-stock error, returns the units that were in stock
    /// when the sale was attempted; otherwise `None`.
    #[must_use]
    pub fn available(&self) -> Option<u32> {
        match self.kind {
            ErrorKind::InsufficientStock { available, .. } => Some(available),
            _ => None,
        }
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated when enabled through the
    /// `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE` environment variables.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for InventoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sku = &self.sku;
        match self.kind {
            ErrorKind::DuplicateSku => write!(f, "an item with SKU `{sku}` already exists"),
            ErrorKind::UnknownSku => write!(f, "no item with SKU `{sku}` exists"),
            ErrorKind::InsufficientStock {
                requested,
                available,
            } => write!(
                f,
                "cannot sell {requested} units of `{sku}`: only {available} in stock"
            ),
            ErrorKind::QuantityOverflow => {
                write!(f, "restocking `{sku}` would exceed the maximum quantity")
            }
        }
    }
}

impl std::error::Error for InventoryError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_display() {
        assert_eq!(Category::Grocery.to_string(), "Grocery");
    }

    #[test]
    fn error_display_mentions_details() {
        let mut inv = Inventory::new();
        inv.add("A", "Apple", 50, Category::Grocery).unwrap();
        inv.restock("A", 2).unwrap();
        let err = inv.sell("A", 5).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("`A`") && msg.contains('5') && msg.contains('2'),
            "{msg}"
        );
    }
}
