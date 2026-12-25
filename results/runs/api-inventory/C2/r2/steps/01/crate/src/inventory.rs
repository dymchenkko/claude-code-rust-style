use std::collections::HashMap;
use std::collections::hash_map::Entry;

use crate::{Category, InventoryError, Item};

/// A shop's inventory: a set of [`Item`]s keyed by SKU.
///
/// All mutating operations are atomic: they either succeed completely or
/// return an [`InventoryError`] and leave the inventory untouched.
///
/// # Examples
///
/// ```
/// use stockroom::{Category, Inventory};
///
/// # fn main() -> Result<(), stockroom::InventoryError> {
/// let mut inventory = Inventory::new();
/// inventory.add("APL-1", "Apple", 50, Category::Grocery)?;
/// inventory.restock("APL-1", 100)?;
/// assert_eq!(inventory.total_value_cents(), 5_000);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Default)]
pub struct Inventory {
    items: HashMap<String, Item>,
    /// Cached sum of `price * quantity` over all items. Every mutation keeps
    /// this in sync and refuses changes that would overflow it.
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
    /// Returns an error for which [`InventoryError::is_duplicate_sku`] is
    /// `true` if an item with this SKU already exists. The existing item is
    /// not modified.
    pub fn add(
        &mut self,
        sku: impl Into<String>,
        name: impl Into<String>,
        price_cents: u64,
        category: Category,
    ) -> Result<(), InventoryError> {
        match self.items.entry(sku.into()) {
            Entry::Occupied(entry) => Err(InventoryError::duplicate_sku(entry.key())),
            Entry::Vacant(entry) => {
                let item = Item::new(entry.key().clone(), name.into(), price_cents, category);
                entry.insert(item);
                Ok(())
            }
        }
    }

    /// Increases the stock of an item by `quantity` units.
    ///
    /// # Errors
    ///
    /// Returns an error, leaving the inventory unchanged, if:
    ///
    /// - no item with this SKU exists ([`InventoryError::is_unknown_sku`]);
    /// - the item's quantity would exceed `u32::MAX`, or the inventory's total
    ///   value would exceed `u64::MAX` ([`InventoryError::is_overflow`]).
    pub fn restock(&mut self, sku: impl AsRef<str>, quantity: u32) -> Result<(), InventoryError> {
        let sku = sku.as_ref();
        let item = self
            .items
            .get_mut(sku)
            .ok_or_else(|| InventoryError::unknown_sku(sku))?;

        let new_quantity = item
            .quantity()
            .checked_add(quantity)
            .ok_or_else(|| InventoryError::quantity_overflow(sku))?;
        let new_total = item
            .price_cents()
            .checked_mul(u64::from(quantity))
            .and_then(|added| self.total_value_cents.checked_add(added))
            .ok_or_else(|| InventoryError::value_overflow(sku))?;

        item.set_quantity(new_quantity);
        self.total_value_cents = new_total;
        Ok(())
    }

    /// Decreases the stock of an item by `quantity` units.
    ///
    /// # Errors
    ///
    /// Returns an error, leaving the inventory unchanged, if:
    ///
    /// - no item with this SKU exists ([`InventoryError::is_unknown_sku`]);
    /// - fewer than `quantity` units are in stock
    ///   ([`InventoryError::is_insufficient_stock`]).
    pub fn sell(&mut self, sku: impl AsRef<str>, quantity: u32) -> Result<(), InventoryError> {
        let sku = sku.as_ref();
        let item = self
            .items
            .get_mut(sku)
            .ok_or_else(|| InventoryError::unknown_sku(sku))?;

        let available = item.quantity();
        let new_quantity = available
            .checked_sub(quantity)
            .ok_or_else(|| InventoryError::insufficient_stock(sku, quantity, available))?;

        // Cannot underflow: the item's stock value is part of the cached total.
        self.total_value_cents -= item.price_cents() * u64::from(quantity);
        item.set_quantity(new_quantity);
        Ok(())
    }

    /// Returns the number of units in stock for `sku`, or `None` if no such
    /// item exists.
    #[must_use]
    pub fn quantity_of(&self, sku: impl AsRef<str>) -> Option<u32> {
        self.get(sku).map(Item::quantity)
    }

    /// Returns the total value of all stock on hand in cents: each item's price
    /// times its quantity, summed over all items.
    ///
    /// This runs in constant time.
    #[must_use]
    pub fn total_value_cents(&self) -> u64 {
        self.total_value_cents
    }

    /// Returns the number of distinct items registered in `category`,
    /// regardless of how many units of each are in stock.
    #[must_use]
    pub fn count_in(&self, category: Category) -> usize {
        self.items
            .values()
            .filter(|item| item.category() == category)
            .count()
    }

    /// Returns the item with the given SKU, or `None` if no such item exists.
    #[must_use]
    pub fn get(&self, sku: impl AsRef<str>) -> Option<&Item> {
        self.items.get(sku.as_ref())
    }

    /// Returns an iterator over all items, in unspecified order.
    pub fn iter(&self) -> impl Iterator<Item = &Item> {
        self.items.values()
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Inventory {
        let mut inv = Inventory::new();
        inv.add("TV", "Television", 50_000, Category::Electronics)
            .unwrap();
        inv.add("PH", "Phone", 30_000, Category::Electronics)
            .unwrap();
        inv.add("MLK", "Milk", 199, Category::Grocery).unwrap();
        inv.add("TSH", "T-Shirt", 1_500, Category::Clothing)
            .unwrap();
        inv
    }

    #[test]
    fn new_inventory_is_empty() {
        let inv = Inventory::new();
        assert!(inv.is_empty());
        assert_eq!(inv.len(), 0);
        assert_eq!(inv.total_value_cents(), 0);
        assert_eq!(inv.count_in(Category::Grocery), 0);
        assert_eq!(inv.quantity_of("X"), None);
        assert!(inv.get("X").is_none());
    }

    #[test]
    fn add_registers_item_with_zero_quantity() {
        let mut inv = Inventory::new();
        inv.add("TV", "Television", 50_000, Category::Electronics)
            .unwrap();

        let item = inv.get("TV").unwrap();
        assert_eq!(item.sku(), "TV");
        assert_eq!(item.name(), "Television");
        assert_eq!(item.price_cents(), 50_000);
        assert_eq!(item.quantity(), 0);
        assert_eq!(item.category(), Category::Electronics);
        assert_eq!(inv.quantity_of("TV"), Some(0));
        assert_eq!(inv.len(), 1);
    }

    #[test]
    fn add_accepts_owned_strings() {
        let mut inv = Inventory::new();
        let sku = String::from("A");
        inv.add(sku.clone(), String::from("Apple"), 1, Category::Grocery)
            .unwrap();
        assert!(inv.get(&sku).is_some());
    }

    #[test]
    fn add_duplicate_sku_fails_and_keeps_original() {
        let mut inv = sample();
        inv.restock("TV", 3).unwrap();

        let err = inv.add("TV", "Other", 1, Category::Grocery).unwrap_err();
        assert!(err.is_duplicate_sku());
        assert!(!err.is_unknown_sku());
        assert_eq!(err.sku(), "TV");

        let item = inv.get("TV").unwrap();
        assert_eq!(item.name(), "Television");
        assert_eq!(item.price_cents(), 50_000);
        assert_eq!(item.quantity(), 3);
        assert_eq!(item.category(), Category::Electronics);
        assert_eq!(inv.total_value_cents(), 150_000);
    }

    #[test]
    fn skus_are_case_sensitive() {
        let mut inv = Inventory::new();
        inv.add("abc", "lower", 1, Category::Grocery).unwrap();
        inv.add("ABC", "upper", 1, Category::Grocery).unwrap();
        assert_eq!(inv.len(), 2);
    }

    #[test]
    fn restock_increases_quantity() {
        let mut inv = sample();
        inv.restock("MLK", 10).unwrap();
        inv.restock("MLK", 5).unwrap();
        assert_eq!(inv.quantity_of("MLK"), Some(15));
    }

    #[test]
    fn restock_zero_is_a_no_op() {
        let mut inv = sample();
        inv.restock("MLK", 0).unwrap();
        assert_eq!(inv.quantity_of("MLK"), Some(0));
    }

    #[test]
    fn restock_unknown_sku_fails() {
        let mut inv = sample();
        let err = inv.restock("NOPE", 1).unwrap_err();
        assert!(err.is_unknown_sku());
        assert_eq!(err.sku(), "NOPE");
        assert!(inv.get("NOPE").is_none());
    }

    #[test]
    fn restock_quantity_overflow_fails_and_changes_nothing() {
        let mut inv = sample();
        inv.restock("MLK", u32::MAX).unwrap();
        let before = inv.total_value_cents();

        let err = inv.restock("MLK", 1).unwrap_err();
        assert!(err.is_overflow());
        assert_eq!(inv.quantity_of("MLK"), Some(u32::MAX));
        assert_eq!(inv.total_value_cents(), before);
    }

    #[test]
    fn restock_value_overflow_fails_and_changes_nothing() {
        let mut inv = Inventory::new();
        inv.add("GOLD", "Gold bar", u64::MAX / 2, Category::Grocery)
            .unwrap();
        inv.restock("GOLD", 2).unwrap();

        let err = inv.restock("GOLD", 1).unwrap_err();
        assert!(err.is_overflow());
        assert_eq!(inv.quantity_of("GOLD"), Some(2));
        assert_eq!(inv.total_value_cents(), (u64::MAX / 2) * 2);
    }

    #[test]
    fn restock_value_overflow_across_items_fails() {
        let mut inv = Inventory::new();
        inv.add("A", "A", u64::MAX, Category::Grocery).unwrap();
        inv.add("B", "B", 1, Category::Grocery).unwrap();
        inv.restock("A", 1).unwrap();

        let err = inv.restock("B", 1).unwrap_err();
        assert!(err.is_overflow());
        assert_eq!(err.sku(), "B");
        assert_eq!(inv.quantity_of("B"), Some(0));
        assert_eq!(inv.total_value_cents(), u64::MAX);
    }

    #[test]
    fn sell_decreases_quantity() {
        let mut inv = sample();
        inv.restock("TSH", 10).unwrap();
        inv.sell("TSH", 4).unwrap();
        assert_eq!(inv.quantity_of("TSH"), Some(6));
    }

    #[test]
    fn sell_entire_stock() {
        let mut inv = sample();
        inv.restock("TSH", 10).unwrap();
        inv.sell("TSH", 10).unwrap();
        assert_eq!(inv.quantity_of("TSH"), Some(0));
        assert_eq!(inv.total_value_cents(), 0);
    }

    #[test]
    fn sell_more_than_in_stock_fails_and_changes_nothing() {
        let mut inv = sample();
        inv.restock("TSH", 3).unwrap();

        let err = inv.sell("TSH", 4).unwrap_err();
        assert!(err.is_insufficient_stock());
        assert_eq!(err.sku(), "TSH");
        assert_eq!(err.stock_shortfall(), Some((4, 3)));
        assert_eq!(inv.quantity_of("TSH"), Some(3));
        assert_eq!(inv.total_value_cents(), 4_500);
    }

    #[test]
    fn sell_from_empty_stock_fails() {
        let mut inv = sample();
        let err = inv.sell("MLK", 1).unwrap_err();
        assert!(err.is_insufficient_stock());
        assert_eq!(inv.quantity_of("MLK"), Some(0));
    }

    #[test]
    fn sell_unknown_sku_fails() {
        let mut inv = sample();
        let err = inv.sell("NOPE", 1).unwrap_err();
        assert!(err.is_unknown_sku());
        assert_eq!(err.stock_shortfall(), None);
        assert!(inv.get("NOPE").is_none());
    }

    #[test]
    fn total_value_sums_price_times_quantity() {
        let mut inv = sample();
        inv.restock("TV", 2).unwrap(); // 100_000
        inv.restock("MLK", 10).unwrap(); // 1_990
        inv.restock("TSH", 3).unwrap(); // 4_500
        assert_eq!(inv.total_value_cents(), 106_490);

        inv.sell("TV", 1).unwrap();
        assert_eq!(inv.total_value_cents(), 56_490);

        let recomputed: u64 = inv.iter().map(Item::value_cents).sum();
        assert_eq!(recomputed, inv.total_value_cents());
    }

    #[test]
    fn free_items_contribute_nothing() {
        let mut inv = Inventory::new();
        inv.add("BAG", "Bag", 0, Category::Grocery).unwrap();
        inv.restock("BAG", u32::MAX).unwrap();
        assert_eq!(inv.total_value_cents(), 0);
    }

    #[test]
    fn count_in_counts_distinct_items_not_units() {
        let mut inv = sample();
        inv.restock("TV", 100).unwrap();
        assert_eq!(inv.count_in(Category::Electronics), 2);
        assert_eq!(inv.count_in(Category::Grocery), 1);
        assert_eq!(inv.count_in(Category::Clothing), 1);
    }

    #[test]
    fn iter_visits_every_item() {
        let inv = sample();
        let mut skus: Vec<_> = inv.iter().map(Item::sku).collect();
        skus.sort_unstable();
        assert_eq!(skus, ["MLK", "PH", "TSH", "TV"]);
    }

    #[test]
    fn error_messages_are_descriptive() {
        let mut inv = sample();
        let msg = inv.sell("TSH", 2).unwrap_err().to_string();
        assert!(msg.contains("TSH"), "{msg}");
        assert!(msg.contains('2') && msg.contains('0'), "{msg}");

        let msg = inv.restock("NOPE", 1).unwrap_err().to_string();
        assert!(msg.contains("NOPE"), "{msg}");
    }

    #[test]
    fn category_display() {
        assert_eq!(Category::Electronics.to_string(), "Electronics");
        assert_eq!(Category::Grocery.to_string(), "Grocery");
        assert_eq!(Category::Clothing.to_string(), "Clothing");
    }

    #[test]
    fn public_types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<Inventory>();
        assert_send_sync::<Item>();
        assert_send_sync::<Category>();
        assert_send_sync::<InventoryError>();
    }
}
