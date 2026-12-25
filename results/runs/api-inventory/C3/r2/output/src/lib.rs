//! Tracks a shop's inventory: items, stock levels and stock value.
//!
//! The central type is [`Inventory`], a collection of [`Item`]s keyed by
//! SKU. Each item has a name, a unit price in cents, a [`Category`] and a
//! quantity on hand. Items start at quantity 0 and change only through
//! [`Inventory::restock`] and [`Inventory::sell`].
//!
//! # Failure guarantees
//!
//! Every mutating operation either succeeds completely or returns an
//! [`Error`] and leaves the inventory untouched. Operations fail when:
//!
//! - adding a SKU that already exists,
//! - restocking or selling a SKU that does not exist,
//! - selling more units than are in stock,
//! - restocking would push an item's quantity past `u32::MAX`, or the total
//!   stock value past `u64::MAX` cents.
//!
//! The last rule means [`Inventory::total_value_cents`] can never overflow.
//!
//! # Examples
//!
//! ```
//! use stockroom::{Category, Inventory};
//!
//! let mut inv = Inventory::new();
//! inv.add("USB-C-1M", "USB-C cable, 1 m", 899, Category::Electronics)?;
//! inv.add("APPLE", "Apple", 45, Category::Grocery)?;
//!
//! inv.restock("USB-C-1M", 10)?;
//! inv.restock("APPLE", 200)?;
//! inv.sell("APPLE", 30)?;
//!
//! assert_eq!(inv.quantity_of("APPLE"), Some(170));
//! assert_eq!(inv.total_value_cents(), 10 * 899 + 170 * 45);
//! assert_eq!(inv.count_in(Category::Grocery), 1);
//!
//! // Failed operations change nothing.
//! let err = inv.sell("APPLE", 1_000).unwrap_err();
//! assert!(err.is_insufficient_stock());
//! assert_eq!(inv.quantity_of("APPLE"), Some(170));
//! # Ok::<(), stockroom::Error>(())
//! ```

mod error;
mod item;

use std::collections::HashMap;
use std::collections::hash_map::Entry;

#[doc(inline)]
pub use error::Error;
#[doc(inline)]
pub use item::{Category, Item};

/// A shop's stock of items, keyed by SKU.
///
/// See the [crate documentation](crate) for an overview and examples.
#[derive(Debug, Clone, Default)]
pub struct Inventory {
    items: HashMap<String, Item>,
    /// Sum of `price * quantity` over all items, kept up to date by
    /// `restock` and `sell` so it is always known to fit in a `u64`.
    total_value_cents: u64,
}

impl Inventory {
    /// Creates an empty inventory.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new item with quantity 0.
    ///
    /// # Errors
    ///
    /// Returns an error for which [`Error::is_duplicate_sku`] is `true` if an
    /// item with the same SKU already exists. The existing item is unchanged.
    ///
    /// # Examples
    ///
    /// ```
    /// use stockroom::{Category, Inventory};
    ///
    /// let mut inv = Inventory::new();
    /// inv.add("MILK-1L", "Milk, 1 l", 129, Category::Grocery)?;
    /// assert!(inv.add("MILK-1L", "Other milk", 99, Category::Grocery).is_err());
    /// # Ok::<(), stockroom::Error>(())
    /// ```
    pub fn add(
        &mut self,
        sku: impl Into<String>,
        name: impl Into<String>,
        price_cents: u64,
        category: Category,
    ) -> Result<(), Error> {
        match self.items.entry(sku.into()) {
            Entry::Occupied(e) => Err(Error::duplicate_sku(e.key())),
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

    /// Increases the quantity of item `sku` by `quantity`.
    ///
    /// # Errors
    ///
    /// Returns an error, leaving the inventory unchanged, if
    ///
    /// - no item with this SKU exists ([`Error::is_unknown_sku`]), or
    /// - the item's quantity would exceed `u32::MAX`, or the total stock value
    ///   would exceed `u64::MAX` cents ([`Error::is_overflow`]).
    ///
    /// # Examples
    ///
    /// ```
    /// use stockroom::{Category, Inventory};
    ///
    /// let mut inv = Inventory::new();
    /// inv.add("SOCKS", "Socks", 499, Category::Clothing)?;
    /// inv.restock("SOCKS", 12)?;
    /// assert_eq!(inv.quantity_of("SOCKS"), Some(12));
    /// # Ok::<(), stockroom::Error>(())
    /// ```
    pub fn restock(&mut self, sku: &str, quantity: u32) -> Result<(), Error> {
        let item = self
            .items
            .get_mut(sku)
            .ok_or_else(|| Error::unknown_sku(sku))?;
        let new_quantity = item
            .quantity
            .checked_add(quantity)
            .ok_or_else(|| Error::overflow(sku))?;
        let new_total = item
            .price_cents
            .checked_mul(u64::from(quantity))
            .and_then(|added| self.total_value_cents.checked_add(added))
            .ok_or_else(|| Error::overflow(sku))?;
        item.quantity = new_quantity;
        self.total_value_cents = new_total;
        Ok(())
    }

    /// Decreases the quantity of item `sku` by `quantity`.
    ///
    /// # Errors
    ///
    /// Returns an error, leaving the inventory unchanged, if
    ///
    /// - no item with this SKU exists ([`Error::is_unknown_sku`]), or
    /// - fewer than `quantity` units are in stock
    ///   ([`Error::is_insufficient_stock`]; see also [`Error::available`]).
    ///
    /// # Examples
    ///
    /// ```
    /// use stockroom::{Category, Inventory};
    ///
    /// let mut inv = Inventory::new();
    /// inv.add("SOCKS", "Socks", 499, Category::Clothing)?;
    /// inv.restock("SOCKS", 12)?;
    /// inv.sell("SOCKS", 5)?;
    /// assert_eq!(inv.quantity_of("SOCKS"), Some(7));
    ///
    /// let err = inv.sell("SOCKS", 8).unwrap_err();
    /// assert_eq!(err.available(), Some(7));
    /// # Ok::<(), stockroom::Error>(())
    /// ```
    pub fn sell(&mut self, sku: &str, quantity: u32) -> Result<(), Error> {
        let item = self
            .items
            .get_mut(sku)
            .ok_or_else(|| Error::unknown_sku(sku))?;
        let Some(new_quantity) = item.quantity.checked_sub(quantity) else {
            return Err(Error::insufficient_stock(sku, quantity, item.quantity));
        };
        // `price * quantity` is part of the running total, which fits in a
        // `u64`, so neither the product nor the subtraction can overflow.
        let removed = item.price_cents * u64::from(quantity);
        item.quantity = new_quantity;
        self.total_value_cents -= removed;
        Ok(())
    }

    /// Returns the quantity in stock of item `sku`, or `None` if it is unknown.
    #[must_use]
    pub fn quantity_of(&self, sku: &str) -> Option<u32> {
        self.items.get(sku).map(Item::quantity)
    }

    /// Returns the total stock value in cents: price times quantity, summed.
    ///
    /// This is maintained incrementally and returned in constant time.
    #[must_use]
    pub fn total_value_cents(&self) -> u64 {
        self.total_value_cents
    }

    /// Returns the number of distinct items in `category`.
    ///
    /// Items are counted regardless of their quantity, so an item that is out
    /// of stock still counts.
    #[must_use]
    pub fn count_in(&self, category: Category) -> usize {
        self.items
            .values()
            .filter(|item| item.category == category)
            .count()
    }

    /// Returns the item with SKU `sku`, or `None` if it is unknown.
    #[must_use]
    pub fn get(&self, sku: &str) -> Option<&Item> {
        self.items.get(sku)
    }
}
