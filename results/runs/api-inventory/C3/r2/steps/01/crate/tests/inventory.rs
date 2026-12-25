//! Integration tests for the public `Inventory` API.

use stockroom::{Category, Error, Inventory};

fn sample() -> Inventory {
    let mut inv = Inventory::new();
    inv.add("TV-55", "55\" TV", 49_900, Category::Electronics)
        .unwrap();
    inv.add("CABLE", "HDMI cable", 1_250, Category::Electronics)
        .unwrap();
    inv.add("BREAD", "Sourdough loaf", 450, Category::Grocery)
        .unwrap();
    inv.add("JEANS", "Jeans", 5_999, Category::Clothing)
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
fn add_registers_item_with_zero_quantity() {
    let mut inv = Inventory::new();
    inv.add(String::from("JEANS"), "Jeans", 5_999, Category::Clothing)
        .unwrap();

    let item = inv.get("JEANS").unwrap();
    assert_eq!(item.sku(), "JEANS");
    assert_eq!(item.name(), "Jeans");
    assert_eq!(item.price_cents(), 5_999);
    assert_eq!(item.quantity(), 0);
    assert_eq!(item.category(), Category::Clothing);
    assert_eq!(inv.quantity_of("JEANS"), Some(0));
}

#[test]
fn add_duplicate_sku_fails_and_keeps_original() {
    let mut inv = sample();
    inv.restock("BREAD", 3).unwrap();

    let err = inv
        .add("BREAD", "Impostor", 1, Category::Clothing)
        .unwrap_err();
    assert!(err.is_duplicate_sku());
    assert_eq!(err.sku(), "BREAD");

    let item = inv.get("BREAD").unwrap();
    assert_eq!(item.name(), "Sourdough loaf");
    assert_eq!(item.price_cents(), 450);
    assert_eq!(item.quantity(), 3);
    assert_eq!(item.category(), Category::Grocery);
    assert_eq!(inv.count_in(Category::Clothing), 1);
}

#[test]
fn skus_are_case_sensitive() {
    let mut inv = sample();
    inv.add("bread", "Lowercase bread", 1, Category::Grocery)
        .unwrap();
    assert_eq!(inv.count_in(Category::Grocery), 2);
}

#[test]
fn restock_accumulates() {
    let mut inv = sample();
    inv.restock("CABLE", 5).unwrap();
    inv.restock("CABLE", 7).unwrap();
    assert_eq!(inv.quantity_of("CABLE"), Some(12));
}

#[test]
fn restock_unknown_sku_fails() {
    let mut inv = sample();
    let err = inv.restock("NOPE", 1).unwrap_err();
    assert!(err.is_unknown_sku());
    assert_eq!(err.sku(), "NOPE");
    assert_eq!(inv.total_value_cents(), 0);
}

#[test]
fn restock_quantity_overflow_fails_and_changes_nothing() {
    let mut inv = Inventory::new();
    inv.add("PIN", "Pin", 1, Category::Clothing).unwrap();
    inv.restock("PIN", u32::MAX).unwrap();

    let err = inv.restock("PIN", 1).unwrap_err();
    assert!(err.is_overflow());
    assert_eq!(inv.quantity_of("PIN"), Some(u32::MAX));
    assert_eq!(inv.total_value_cents(), u64::from(u32::MAX));
}

#[test]
fn restock_total_value_overflow_fails_and_changes_nothing() {
    let mut inv = Inventory::new();
    inv.add("GOLD", "Gold bar", u64::MAX / 2, Category::Grocery)
        .unwrap();
    inv.add("PLATINUM", "Platinum bar", u64::MAX / 2, Category::Grocery)
        .unwrap();
    inv.restock("GOLD", 1).unwrap();
    inv.restock("PLATINUM", 1).unwrap();

    // Each item's value fits on its own, but the sum would not.
    let err = inv.restock("GOLD", 1).unwrap_err();
    assert!(err.is_overflow());
    assert_eq!(inv.quantity_of("GOLD"), Some(1));
    assert_eq!(inv.total_value_cents(), (u64::MAX / 2) * 2);

    // A single item whose own value would overflow.
    let mut inv = Inventory::new();
    inv.add("YACHT", "Yacht", u64::MAX, Category::Grocery)
        .unwrap();
    assert!(inv.restock("YACHT", 2).unwrap_err().is_overflow());
    assert_eq!(inv.quantity_of("YACHT"), Some(0));
}

#[test]
fn sell_decreases_quantity() {
    let mut inv = sample();
    inv.restock("TV-55", 4).unwrap();
    inv.sell("TV-55", 3).unwrap();
    assert_eq!(inv.quantity_of("TV-55"), Some(1));
    inv.sell("TV-55", 1).unwrap();
    assert_eq!(inv.quantity_of("TV-55"), Some(0));
}

#[test]
fn sell_more_than_stock_fails_and_changes_nothing() {
    let mut inv = sample();
    inv.restock("JEANS", 2).unwrap();
    let before = inv.total_value_cents();

    let err = inv.sell("JEANS", 3).unwrap_err();
    assert!(err.is_insufficient_stock());
    assert_eq!(err.available(), Some(2));
    assert_eq!(err.sku(), "JEANS");
    assert_eq!(inv.quantity_of("JEANS"), Some(2));
    assert_eq!(inv.total_value_cents(), before);
}

#[test]
fn sell_from_empty_stock_fails() {
    let mut inv = sample();
    let err = inv.sell("BREAD", 1).unwrap_err();
    assert!(err.is_insufficient_stock());
    assert_eq!(err.available(), Some(0));
}

#[test]
fn sell_unknown_sku_fails() {
    let mut inv = sample();
    let err = inv.sell("NOPE", 1).unwrap_err();
    assert!(err.is_unknown_sku());
    assert!(!err.is_insufficient_stock());
    assert_eq!(err.available(), None);
}

#[test]
fn total_value_sums_price_times_quantity() {
    let mut inv = sample();
    inv.restock("TV-55", 2).unwrap();
    inv.restock("CABLE", 10).unwrap();
    inv.restock("BREAD", 20).unwrap();
    // JEANS left at 0, contributes nothing.
    assert_eq!(inv.total_value_cents(), 2 * 49_900 + 10 * 1_250 + 20 * 450);

    inv.sell("CABLE", 4).unwrap();
    inv.sell("TV-55", 2).unwrap();
    assert_eq!(inv.total_value_cents(), 6 * 1_250 + 20 * 450);
}

#[test]
fn count_in_counts_distinct_items_regardless_of_stock() {
    let mut inv = sample();
    inv.restock("CABLE", 100).unwrap();
    assert_eq!(inv.count_in(Category::Electronics), 2);
    assert_eq!(inv.count_in(Category::Grocery), 1);
    assert_eq!(inv.count_in(Category::Clothing), 1);
}

#[test]
fn errors_render_useful_messages() {
    let mut inv = sample();
    inv.restock("JEANS", 1).unwrap();

    let msg = inv.sell("JEANS", 5).unwrap_err().to_string();
    assert!(msg.contains("JEANS"), "{msg}");
    assert!(msg.contains('5') && msg.contains('1'), "{msg}");

    let msg = inv
        .add("JEANS", "x", 1, Category::Clothing)
        .unwrap_err()
        .to_string();
    assert!(msg.contains("already exists"), "{msg}");
}

#[test]
fn error_is_std_error_send_sync() {
    fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_traits::<Error>();
}

#[test]
fn inventory_and_item_are_send_sync() {
    fn assert_traits<T: Send + Sync>() {}
    assert_traits::<Inventory>();
    assert_traits::<stockroom::Item>();
}
