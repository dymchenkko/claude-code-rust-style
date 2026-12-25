use std::collections::HashMap;

use crate::{Category, Error, Item};

/// A shop's stock of items, keyed by SKU.
///
/// See the [crate-level documentation](crate) for an overview and examples.
#[derive(Debug, Clone, Default)]
pub struct Inventory {
    items: HashMap<String, Item>,
    /// Sum of `price_cents * quantity` over all items.
    ///
    /// Kept up to date by every mutation. Restocks that would overflow it are
    /// rejected, so the sum of any subset of item values also fits in a `u64`.
    total_value_cents: u64,
}

impl Inventory {
    /// Creates an empty inventory.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new item with SKU `sku`, a quantity of zero, and the given details.
    ///
    /// # Examples
    ///
    /// ```
    /// use stockroom::{Category, Inventory};
    ///
    /// let mut inventory = Inventory::new();
    /// inventory.add("MILK-1L", "Milk 1L", 129, Category::Grocery).unwrap();
    /// assert_eq!(inventory.quantity_of("MILK-1L"), Some(0));
    ///
    /// let err = inventory.add("MILK-1L", "Other milk", 99, Category::Grocery).unwrap_err();
    /// assert!(err.is_duplicate_sku());
    /// ```
    ///
    /// # Errors
    ///
    /// Fails with [`Error::is_duplicate_sku`] if an item with `sku` is already
    /// registered. The existing item is left unchanged.
    pub fn add(
        &mut self,
        sku: impl Into<String>,
        name: impl Into<String>,
        price_cents: u64,
        category: Category,
    ) -> Result<(), Error> {
        let sku = sku.into();
        if self.items.contains_key(&sku) {
            return Err(Error::duplicate_sku(&sku));
        }
        let item = Item::new(sku.clone(), name.into(), price_cents, category);
        self.items.insert(sku, item);
        Ok(())
    }

    /// Adds `quantity` units to the stock of the item with SKU `sku`.
    ///
    /// # Examples
    ///
    /// ```
    /// use stockroom::{Category, Inventory};
    ///
    /// # fn main() -> Result<(), stockroom::Error> {
    /// let mut inventory = Inventory::new();
    /// inventory.add("CABLE", "USB-C cable", 999, Category::Electronics)?;
    /// inventory.restock("CABLE", 5)?;
    /// inventory.restock("CABLE", 5)?;
    /// assert_eq!(inventory.quantity_of("CABLE"), Some(10));
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Fails, leaving the inventory unchanged, if
    /// - no item with `sku` exists ([`Error::is_unknown_sku`]), or
    /// - the new quantity would exceed `u32::MAX` or the total stock value would exceed
    ///   `u64::MAX` cents ([`Error::is_overflow`]).
    pub fn restock(&mut self, sku: impl AsRef<str>, quantity: u32) -> Result<(), Error> {
        let sku = sku.as_ref();
        let item = self
            .items
            .get_mut(sku)
            .ok_or_else(|| Error::unknown_sku(sku))?;

        let new_quantity = item
            .quantity()
            .checked_add(quantity)
            .ok_or_else(|| Error::overflow(sku))?;
        let new_total = item
            .price_cents()
            .checked_mul(u64::from(quantity))
            .and_then(|added| self.total_value_cents.checked_add(added))
            .ok_or_else(|| Error::overflow(sku))?;

        item.set_quantity(new_quantity);
        self.total_value_cents = new_total;
        Ok(())
    }

    /// Removes `quantity` units from the stock of the item with SKU `sku`.
    ///
    /// # Examples
    ///
    /// ```
    /// use stockroom::{Category, Inventory};
    ///
    /// # fn main() -> Result<(), stockroom::Error> {
    /// let mut inventory = Inventory::new();
    /// inventory.add("SOCKS", "Socks", 499, Category::Clothing)?;
    /// inventory.restock("SOCKS", 3)?;
    /// inventory.sell("SOCKS", 2)?;
    /// assert_eq!(inventory.quantity_of("SOCKS"), Some(1));
    ///
    /// let err = inventory.sell("SOCKS", 2).unwrap_err();
    /// assert!(err.is_insufficient_stock());
    /// assert_eq!(err.available(), Some(1));
    /// assert_eq!(inventory.quantity_of("SOCKS"), Some(1));
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Fails, leaving the inventory unchanged, if
    /// - no item with `sku` exists ([`Error::is_unknown_sku`]), or
    /// - fewer than `quantity` units are in stock ([`Error::is_insufficient_stock`]).
    pub fn sell(&mut self, sku: impl AsRef<str>, quantity: u32) -> Result<(), Error> {
        let sku = sku.as_ref();
        let item = self
            .items
            .get_mut(sku)
            .ok_or_else(|| Error::unknown_sku(sku))?;

        let available = item.quantity();
        let new_quantity = available
            .checked_sub(quantity)
            .ok_or_else(|| Error::insufficient_stock(sku, quantity, available))?;

        // `price * quantity <= price * available <= total_value_cents`, as the item's
        // value is part of the (non-overflowing) total, so neither operation can overflow.
        let removed = item.price_cents() * u64::from(quantity);
        self.total_value_cents -= removed;
        item.set_quantity(new_quantity);
        Ok(())
    }

    /// Returns the item with SKU `sku`, or `None` if it is not registered.
    #[must_use]
    pub fn get(&self, sku: impl AsRef<str>) -> Option<&Item> {
        self.items.get(sku.as_ref())
    }

    /// Returns the quantity in stock of the item with SKU `sku`, or `None` if unknown.
    #[must_use]
    pub fn quantity_of(&self, sku: impl AsRef<str>) -> Option<u32> {
        self.get(sku).map(Item::quantity)
    }

    /// Returns the total stock value in cents: price times quantity, summed over all items.
    ///
    /// This is a constant-time operation; the total is maintained as stock changes.
    #[must_use]
    pub fn total_value_cents(&self) -> u64 {
        self.total_value_cents
    }

    /// Returns the number of distinct items registered in `category`.
    ///
    /// This counts items (SKUs), not units in stock; items with a quantity of zero are
    /// included.
    #[must_use]
    pub fn count_in(&self, category: Category) -> usize {
        self.items
            .values()
            .filter(|item| item.category() == category)
            .count()
    }
}
