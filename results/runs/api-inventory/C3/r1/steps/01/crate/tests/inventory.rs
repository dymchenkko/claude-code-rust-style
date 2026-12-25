//! Integration tests for the public `stockroom` API.

use stockroom::{Category, Error, Inventory};

/// Builds an inventory with a few items across all categories.
fn sample() -> Inventory {
    let mut inv = Inventory::new();
    inv.add("TV", "Television", 50_000, Category::Electronics)
        .unwrap();
    inv.add("PHONE", "Phone", 30_000, Category::Electronics)
        .unwrap();
    inv.add("APPLE", "Apple", 50, Category::Grocery).unwrap();
    inv.add("SHIRT", "Shirt", 2_000, Category::Clothing)
        .unwrap();
    inv
}

#[test]
fn new_inventory_is_empty() {
    let inv = Inventory::new();
    assert_eq!(inv.total_value_cents(), 0);
    assert_eq!(inv.count_in(Category::Electronics), 0);
    assert_eq!(inv.quantity_of("ANY"), None);
    assert!(inv.get("ANY").is_none());
}

#[test]
fn added_item_exposes_its_fields_and_starts_empty() {
    let mut inv = Inventory::new();
    inv.add(
        String::from("SKU-1"),
        "Widget",
        1_234,
        Category::Electronics,
    )
    .unwrap();

    let item = inv.get("SKU-1").unwrap();
    assert_eq!(item.sku(), "SKU-1");
    assert_eq!(item.name(), "Widget");
    assert_eq!(item.price_cents(), 1_234);
    assert_eq!(item.quantity(), 0);
    assert_eq!(item.category(), Category::Electronics);
    assert_eq!(inv.quantity_of("SKU-1"), Some(0));
}

#[test]
fn adding_duplicate_sku_fails_and_keeps_original() {
    let mut inv = sample();
    inv.restock("TV", 2).unwrap();

    let err = inv
        .add("TV", "Other TV", 1, Category::Clothing)
        .unwrap_err();
    assert!(err.is_duplicate_sku());
    assert!(!err.is_unknown_sku());
    assert_eq!(err.sku(), "TV");

    let item = inv.get("TV").unwrap();
    assert_eq!(item.name(), "Television");
    assert_eq!(item.price_cents(), 50_000);
    assert_eq!(item.quantity(), 2);
    assert_eq!(item.category(), Category::Electronics);
    assert_eq!(inv.count_in(Category::Clothing), 1);
}

#[test]
fn skus_are_case_sensitive() {
    let mut inv = Inventory::new();
    inv.add("abc", "lower", 1, Category::Grocery).unwrap();
    inv.add("ABC", "upper", 1, Category::Grocery).unwrap();
    assert_eq!(inv.count_in(Category::Grocery), 2);
}

#[test]
fn restock_accumulates() {
    let mut inv = sample();
    inv.restock("APPLE", 10).unwrap();
    inv.restock("APPLE", 5).unwrap();
    inv.restock("APPLE", 0).unwrap();
    assert_eq!(inv.quantity_of("APPLE"), Some(15));
}

#[test]
fn restock_unknown_sku_fails() {
    let mut inv = sample();
    let err = inv.restock("MISSING", 1).unwrap_err();
    assert!(err.is_unknown_sku());
    assert_eq!(err.sku(), "MISSING");
    assert_eq!(inv.total_value_cents(), 0);
}

#[test]
fn sell_decreases_quantity_down_to_zero() {
    let mut inv = sample();
    inv.restock("SHIRT", 4).unwrap();
    inv.sell("SHIRT", 3).unwrap();
    assert_eq!(inv.quantity_of("SHIRT"), Some(1));
    inv.sell("SHIRT", 1).unwrap();
    assert_eq!(inv.quantity_of("SHIRT"), Some(0));
    assert_eq!(inv.total_value_cents(), 0);
}

#[test]
fn overselling_fails_and_changes_nothing() {
    let mut inv = sample();
    inv.restock("PHONE", 2).unwrap();
    let before = inv.total_value_cents();

    let err = inv.sell("PHONE", 3).unwrap_err();
    assert!(err.is_insufficient_stock());
    assert_eq!(err.requested(), Some(3));
    assert_eq!(err.available(), Some(2));
    assert_eq!(err.sku(), "PHONE");

    assert_eq!(inv.quantity_of("PHONE"), Some(2));
    assert_eq!(inv.total_value_cents(), before);
}

#[test]
fn selling_from_empty_stock_fails() {
    let mut inv = sample();
    let err = inv.sell("TV", 1).unwrap_err();
    assert!(err.is_insufficient_stock());
    assert_eq!(err.available(), Some(0));
}

#[test]
fn selling_unknown_sku_fails_and_changes_nothing() {
    let mut inv = sample();
    inv.restock("TV", 1).unwrap();
    let err = inv.sell("MISSING", 1).unwrap_err();
    assert!(err.is_unknown_sku());
    assert_eq!(err.requested(), None);
    assert_eq!(inv.quantity_of("TV"), Some(1));
    assert_eq!(inv.total_value_cents(), 50_000);
}

#[test]
fn total_value_matches_sum_of_price_times_quantity() {
    let mut inv = sample();
    inv.restock("TV", 3).unwrap();
    inv.restock("PHONE", 7).unwrap();
    inv.restock("APPLE", 1_000).unwrap();
    inv.restock("SHIRT", 12).unwrap();
    inv.sell("PHONE", 2).unwrap();
    inv.sell("APPLE", 333).unwrap();

    let expected: u64 = ["TV", "PHONE", "APPLE", "SHIRT"]
        .iter()
        .map(|sku| {
            let item = inv.get(sku).unwrap();
            item.price_cents() * u64::from(item.quantity())
        })
        .sum();
    assert_eq!(inv.total_value_cents(), expected);
    assert_eq!(expected, 3 * 50_000 + 5 * 30_000 + 667 * 50 + 12 * 2_000);
}

#[test]
fn zero_priced_items_contribute_nothing() {
    let mut inv = Inventory::new();
    inv.add("FREE", "Sample", 0, Category::Grocery).unwrap();
    inv.restock("FREE", u32::MAX).unwrap();
    assert_eq!(inv.total_value_cents(), 0);
    assert_eq!(inv.quantity_of("FREE"), Some(u32::MAX));
}

#[test]
fn count_in_counts_items_not_units() {
    let mut inv = sample();
    inv.restock("TV", 100).unwrap();
    assert_eq!(inv.count_in(Category::Electronics), 2);
    assert_eq!(inv.count_in(Category::Grocery), 1);
    assert_eq!(inv.count_in(Category::Clothing), 1);
}

#[test]
fn restock_overflowing_quantity_fails_and_changes_nothing() {
    let mut inv = Inventory::new();
    inv.add("BOLT", "Bolt", 1, Category::Electronics).unwrap();
    inv.restock("BOLT", u32::MAX).unwrap();

    let err = inv.restock("BOLT", 1).unwrap_err();
    assert!(err.is_overflow());
    assert_eq!(inv.quantity_of("BOLT"), Some(u32::MAX));
    assert_eq!(inv.total_value_cents(), u64::from(u32::MAX));
}

#[test]
fn restock_overflowing_item_value_fails_and_changes_nothing() {
    let mut inv = Inventory::new();
    inv.add("GOLD", "Gold bar", u64::MAX, Category::Electronics)
        .unwrap();
    inv.restock("GOLD", 1).unwrap();

    let err = inv.restock("GOLD", 1).unwrap_err();
    assert!(err.is_overflow());
    assert_eq!(inv.quantity_of("GOLD"), Some(1));
    assert_eq!(inv.total_value_cents(), u64::MAX);
}

#[test]
fn restock_overflowing_total_across_items_fails() {
    let half = u64::MAX / 2 + 1;
    let mut inv = Inventory::new();
    inv.add("A", "A", half, Category::Grocery).unwrap();
    inv.add("B", "B", half, Category::Grocery).unwrap();
    inv.restock("A", 1).unwrap();

    let err = inv.restock("B", 1).unwrap_err();
    assert!(err.is_overflow());
    assert_eq!(inv.quantity_of("B"), Some(0));
    assert_eq!(inv.total_value_cents(), half);

    // Freeing up value makes room again.
    inv.sell("A", 1).unwrap();
    inv.restock("B", 1).unwrap();
    assert_eq!(inv.total_value_cents(), half);
}

#[test]
fn error_display_names_the_sku() {
    let mut inv = sample();
    inv.restock("APPLE", 1).unwrap();
    let msg = inv.sell("APPLE", 5).unwrap_err().to_string();
    assert!(msg.contains("APPLE"), "{msg}");
    assert!(msg.contains('5') && msg.contains('1'), "{msg}");

    let msg = inv.restock("NOPE", 1).unwrap_err().to_string();
    assert!(msg.contains("NOPE"), "{msg}");
}

#[test]
fn error_is_a_thread_safe_std_error() {
    fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_traits::<Error>();

    let boxed: Box<dyn std::error::Error + Send + Sync> =
        Box::new(Inventory::new().sell("X", 1).unwrap_err());
    assert!(boxed.to_string().contains('X'));
}

#[test]
fn inventory_and_items_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Inventory>();
    assert_send_sync::<stockroom::Item>();
}

#[test]
fn category_display_is_readable() {
    assert_eq!(Category::Electronics.to_string(), "Electronics");
    assert_eq!(Category::Grocery.to_string(), "Grocery");
    assert_eq!(Category::Clothing.to_string(), "Clothing");
}
