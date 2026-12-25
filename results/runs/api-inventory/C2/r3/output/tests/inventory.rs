//! Integration tests for the public `stockroom` API.

use stockroom::{Category, Inventory};

fn sample() -> Inventory {
    let mut inv = Inventory::new();
    inv.add("TV", "Television", 50_000, Category::Electronics)
        .unwrap();
    inv.add("APL", "Apple", 40, Category::Grocery).unwrap();
    inv.add("TEE", "T-Shirt", 1_500, Category::Clothing)
        .unwrap();
    inv.add("RAD", "Radio", 2_000, Category::Electronics)
        .unwrap();
    inv
}

#[test]
fn new_inventory_is_empty() {
    let inv = Inventory::new();
    assert!(inv.is_empty());
    assert_eq!(inv.total_value_cents(), 0);
    assert_eq!(inv.count_in(Category::Electronics), 0);
    assert_eq!(inv.quantity_of("X"), None);
    assert!(inv.get("X").is_none());
}

#[test]
fn add_registers_item_with_zero_quantity() {
    let mut inv = Inventory::new();
    inv.add(
        "TV",
        String::from("Television"),
        50_000,
        Category::Electronics,
    )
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
fn add_duplicate_sku_fails_and_keeps_original() {
    let mut inv = sample();
    inv.restock("TV", 3).unwrap();
    let err = inv.add("TV", "Other", 1, Category::Grocery).unwrap_err();
    assert!(err.is_duplicate_sku());
    assert_eq!(err.sku(), "TV");
    let item = inv.get("TV").unwrap();
    assert_eq!(item.name(), "Television");
    assert_eq!(item.quantity(), 3);
    assert_eq!(item.category(), Category::Electronics);
    assert_eq!(inv.len(), 4);
}

#[test]
fn restock_increases_quantity() {
    let mut inv = sample();
    inv.restock("APL", 10).unwrap();
    inv.restock("APL", 5).unwrap();
    assert_eq!(inv.quantity_of("APL"), Some(15));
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
fn restock_overflow_fails_and_changes_nothing() {
    let mut inv = sample();
    inv.restock("APL", u32::MAX).unwrap();
    let err = inv.restock("APL", 1).unwrap_err();
    assert!(err.is_quantity_overflow());
    assert_eq!(inv.quantity_of("APL"), Some(u32::MAX));
}

#[test]
fn sell_decreases_quantity() {
    let mut inv = sample();
    inv.restock("TEE", 10).unwrap();
    inv.sell("TEE", 4).unwrap();
    assert_eq!(inv.quantity_of("TEE"), Some(6));
    inv.sell("TEE", 6).unwrap();
    assert_eq!(inv.quantity_of("TEE"), Some(0));
}

#[test]
fn sell_more_than_stock_fails_and_changes_nothing() {
    let mut inv = sample();
    inv.restock("TEE", 3).unwrap();
    let err = inv.sell("TEE", 4).unwrap_err();
    assert!(err.is_insufficient_stock());
    assert!(!err.is_unknown_sku());
    assert_eq!(err.available(), Some(3));
    assert_eq!(inv.quantity_of("TEE"), Some(3));
}

#[test]
fn sell_unknown_sku_fails_and_changes_nothing() {
    let mut inv = sample();
    inv.restock("TV", 2).unwrap();
    let before = inv.total_value_cents();
    let err = inv.sell("NOPE", 1).unwrap_err();
    assert!(err.is_unknown_sku());
    assert_eq!(err.available(), None);
    assert_eq!(inv.total_value_cents(), before);
    assert_eq!(inv.len(), 4);
}

#[test]
fn total_value_sums_price_times_quantity() {
    let mut inv = sample();
    inv.restock("TV", 2).unwrap(); // 100_000
    inv.restock("APL", 25).unwrap(); // 1_000
    inv.restock("TEE", 1).unwrap(); // 1_500
    // RAD stays at 0.
    assert_eq!(inv.total_value_cents(), 102_500);
    inv.sell("TV", 1).unwrap();
    assert_eq!(inv.total_value_cents(), 52_500);
}

#[test]
fn total_value_saturates_instead_of_overflowing() {
    let mut inv = Inventory::new();
    inv.add("GOLD", "Gold bar", u64::MAX, Category::Grocery)
        .unwrap();
    inv.add("GOLD2", "Gold bar", u64::MAX, Category::Grocery)
        .unwrap();
    inv.restock("GOLD", 2).unwrap();
    inv.restock("GOLD2", 1).unwrap();
    assert_eq!(inv.total_value_cents(), u64::MAX);
}

#[test]
fn count_in_counts_items_per_category() {
    let inv = sample();
    assert_eq!(inv.count_in(Category::Electronics), 2);
    assert_eq!(inv.count_in(Category::Grocery), 1);
    assert_eq!(inv.count_in(Category::Clothing), 1);
}

#[test]
fn errors_are_std_errors() {
    let mut inv = Inventory::new();
    let err: Box<dyn std::error::Error> = Box::new(inv.sell("X", 1).unwrap_err());
    assert!(err.to_string().contains('X'));
}

#[test]
fn types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Inventory>();
    assert_send_sync::<stockroom::Item>();
    assert_send_sync::<stockroom::InventoryError>();
}
