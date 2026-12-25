use std::collections::{HashMap, hash_map};
use std::iter::FusedIterator;

use crate::error::{Error, ErrorKind};
use crate::{Category, Item};

/// A shop's collection of items and their stock levels, keyed by SKU.
///
/// See the [crate documentation](crate) for an overview and example.
#[derive(Debug, Clone, Default)]
pub struct Inventory {
    items: HashMap<String, Item>,
    // Sum of `price_cents * quantity` over all items, maintained on every
    // stock change. `restock` refuses changes that would overflow it, so it
    // is always exact.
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
    /// Fails with [`Error::is_duplicate_sku`] if an item with `sku` is
    /// already registered; the existing item is left unchanged.
    pub fn add(
        &mut self,
        sku: impl Into<String>,
        name: impl Into<String>,
        price_cents: u64,
        category: Category,
    ) -> Result<(), Error> {
        let sku = sku.into();
        match self.items.entry(sku) {
            hash_map::Entry::Occupied(entry) => {
                Err(Error::new(ErrorKind::DuplicateSku, entry.key().as_str()))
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
    /// Nothing is changed on failure. Fails with
    ///
    /// - [`Error::is_unknown_sku`] if no item with `sku` is registered,
    /// - [`Error::is_overflow`] if the item's quantity would exceed
    ///   `u32::MAX`, or the total stock value would exceed `u64::MAX` cents.
    pub fn restock(&mut self, sku: impl AsRef<str>, quantity: u32) -> Result<(), Error> {
        let sku = sku.as_ref();
        let item = self
            .items
            .get_mut(sku)
            .ok_or_else(|| Error::new(ErrorKind::UnknownSku, sku))?;

        let new_quantity = item.quantity.checked_add(quantity);
        let new_total = item
            .price_cents
            .checked_mul(u64::from(quantity))
            .and_then(|added| self.total_value_cents.checked_add(added));
        let (Some(new_quantity), Some(new_total)) = (new_quantity, new_total) else {
            return Err(Error::new(ErrorKind::Overflow, sku));
        };

        item.quantity = new_quantity;
        self.total_value_cents = new_total;
        Ok(())
    }

    /// Decreases the quantity of the item with `sku` by `quantity`.
    ///
    /// # Errors
    ///
    /// Nothing is changed on failure. Fails with
    ///
    /// - [`Error::is_unknown_sku`] if no item with `sku` is registered,
    /// - [`Error::is_insufficient_stock`] if fewer than `quantity` units are
    ///   in stock.
    pub fn sell(&mut self, sku: impl AsRef<str>, quantity: u32) -> Result<(), Error> {
        let sku = sku.as_ref();
        let item = self
            .items
            .get_mut(sku)
            .ok_or_else(|| Error::new(ErrorKind::UnknownSku, sku))?;

        let Some(new_quantity) = item.quantity.checked_sub(quantity) else {
            let kind = ErrorKind::InsufficientStock {
                available: item.quantity,
                requested: quantity,
            };
            return Err(Error::new(kind, sku));
        };

        // The sold units' value is part of `total_value_cents`, which fit in
        // a u64, so neither the product nor the subtraction can overflow.
        item.quantity = new_quantity;
        self.total_value_cents -= item.price_cents * u64::from(quantity);
        Ok(())
    }

    /// Returns the item with `sku`, or `None` if it is not registered.
    #[must_use]
    pub fn get(&self, sku: impl AsRef<str>) -> Option<&Item> {
        self.items.get(sku.as_ref())
    }

    /// Returns the quantity in stock of the item with `sku`.
    ///
    /// Returns `None` if no item with `sku` is registered, which is distinct
    /// from `Some(0)` for a registered item that is out of stock.
    #[must_use]
    pub fn quantity_of(&self, sku: impl AsRef<str>) -> Option<u32> {
        self.get(sku).map(Item::quantity)
    }

    /// Returns the value of all stock: price times quantity, summed over items.
    #[must_use]
    pub fn total_value_cents(&self) -> u64 {
        self.total_value_cents
    }

    /// Returns the number of registered items in `category`.
    ///
    /// This counts distinct items regardless of stock, not units.
    #[must_use]
    pub fn count_in(&self, category: Category) -> usize {
        self.items
            .values()
            .filter(|item| item.category == category)
            .count()
    }

    /// Returns the number of registered items.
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

/// An iterator over the items of an [`Inventory`].
///
/// Created by [`Inventory::iter`]. Items are yielded in unspecified order.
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

impl FusedIterator for Iter<'_> {}
