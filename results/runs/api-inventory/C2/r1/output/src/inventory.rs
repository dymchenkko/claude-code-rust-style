use std::collections::HashMap;
use std::collections::hash_map;

use crate::error::ErrorKind;
use crate::{Category, InventoryError, Item};

/// A shop's inventory: a set of [`Item`]s keyed by SKU.
///
/// # Examples
///
/// ```
/// use stockroom::{Category, Inventory};
///
/// # fn main() -> Result<(), stockroom::InventoryError> {
/// let mut inventory = Inventory::new();
/// inventory.add("MILK-1L", "Milk, 1 litre", 129, Category::Grocery)?;
/// inventory.restock("MILK-1L", 40)?;
///
/// let milk = inventory.get("MILK-1L").expect("just added");
/// assert_eq!(milk.name(), "Milk, 1 litre");
/// assert_eq!(milk.quantity(), 40);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Default)]
pub struct Inventory {
    items: HashMap<String, Item>,
    /// Cached sum of `price_cents * quantity` over all items. Kept exact by
    /// rejecting operations that would overflow it.
    total_value_cents: u64,
}

impl Inventory {
    /// Creates an empty inventory.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new item with a quantity of 0.
    ///
    /// # Errors
    ///
    /// Returns an error for which [`InventoryError::is_duplicate_sku`] is
    /// `true` if an item with `sku` already exists. The existing item is left
    /// unchanged.
    pub fn add(
        &mut self,
        sku: impl Into<String>,
        name: impl Into<String>,
        price_cents: u64,
        category: Category,
    ) -> Result<(), InventoryError> {
        match self.items.entry(sku.into()) {
            hash_map::Entry::Occupied(entry) => {
                Err(InventoryError::new(ErrorKind::DuplicateSku, entry.key()))
            }
            hash_map::Entry::Vacant(entry) => {
                let sku = entry.key().clone();
                entry.insert(Item {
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

    /// Increases the quantity of the item with `sku` by `quantity`.
    ///
    /// # Errors
    ///
    /// Returns an error, and leaves the inventory unchanged, if:
    ///
    /// - no item with `sku` exists ([`InventoryError::is_unknown_sku`]), or
    /// - the item's quantity would exceed [`u32::MAX`], or the inventory's
    ///   total value would exceed [`u64::MAX`] cents
    ///   ([`InventoryError::is_overflow`]).
    pub fn restock(&mut self, sku: impl AsRef<str>, quantity: u32) -> Result<(), InventoryError> {
        let sku = sku.as_ref();
        let item = self
            .items
            .get_mut(sku)
            .ok_or_else(|| InventoryError::new(ErrorKind::UnknownSku, sku))?;

        let new_quantity = item
            .quantity
            .checked_add(quantity)
            .ok_or_else(|| InventoryError::new(ErrorKind::QuantityOverflow, sku))?;
        let new_total = item
            .price_cents
            .checked_mul(u64::from(quantity))
            .and_then(|added| self.total_value_cents.checked_add(added))
            .ok_or_else(|| InventoryError::new(ErrorKind::ValueOverflow, sku))?;

        item.quantity = new_quantity;
        self.total_value_cents = new_total;
        Ok(())
    }

    /// Decreases the quantity of the item with `sku` by `quantity`.
    ///
    /// # Errors
    ///
    /// Returns an error, and leaves the inventory unchanged, if:
    ///
    /// - no item with `sku` exists ([`InventoryError::is_unknown_sku`]), or
    /// - fewer than `quantity` units are in stock
    ///   ([`InventoryError::is_insufficient_stock`]).
    pub fn sell(&mut self, sku: impl AsRef<str>, quantity: u32) -> Result<(), InventoryError> {
        let sku = sku.as_ref();
        let item = self
            .items
            .get_mut(sku)
            .ok_or_else(|| InventoryError::new(ErrorKind::UnknownSku, sku))?;

        let new_quantity = item.quantity.checked_sub(quantity).ok_or_else(|| {
            InventoryError::new(
                ErrorKind::InsufficientStock {
                    requested: quantity,
                    available: item.quantity,
                },
                sku,
            )
        })?;

        // The removed value is part of the cached total, so neither operation
        // can fail while the invariant holds; saturate rather than panic.
        let removed = item.price_cents.saturating_mul(u64::from(quantity));
        self.total_value_cents = self.total_value_cents.saturating_sub(removed);
        item.quantity = new_quantity;
        Ok(())
    }

    /// Returns the item with `sku`, or `None` if it does not exist.
    #[must_use]
    pub fn get(&self, sku: impl AsRef<str>) -> Option<&Item> {
        self.items.get(sku.as_ref())
    }

    /// Returns the quantity in stock of the item with `sku`, or `None` if it
    /// does not exist.
    #[must_use]
    pub fn quantity_of(&self, sku: impl AsRef<str>) -> Option<u32> {
        self.get(sku).map(Item::quantity)
    }

    /// Returns the value of all stock in cents: each item's price times its
    /// quantity, summed over all items.
    ///
    /// This is always exact; operations that would overflow it are rejected.
    #[must_use]
    pub fn total_value_cents(&self) -> u64 {
        self.total_value_cents
    }

    /// Returns the number of distinct items in `category`, regardless of
    /// their quantity in stock.
    #[must_use]
    pub fn count_in(&self, category: Category) -> usize {
        self.items
            .values()
            .filter(|item| item.category == category)
            .count()
    }

    /// Returns the number of distinct items in the inventory.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` if the inventory contains no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns an iterator over all items, in arbitrary order.
    #[must_use]
    pub fn iter(&self) -> Iter<'_> {
        Iter {
            inner: self.items.values(),
        }
    }
}

impl<'a> IntoIterator for &'a Inventory {
    type Item = &'a Item;
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// An iterator over the items of an [`Inventory`], created by
/// [`Inventory::iter`].
#[derive(Debug, Clone)]
pub struct Iter<'a> {
    inner: hash_map::Values<'a, String, Item>,
}

impl<'a> Iterator for Iter<'a> {
    type Item = &'a Item;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl ExactSizeIterator for Iter<'_> {}

impl std::iter::FusedIterator for Iter<'_> {}
