//! Integration tests for the public `stockroom` API.

use stockroom::{Category, Inventory, InventoryError};

fn sample() -> Inventory {
    let mut inv = Inventory::new();
    inv.add("TV", "Television", 50_000, Category::Electronics)
        .expect("add TV");
    inv.add("APPLE", "Apple", 50, Category::Grocery)
        .expect("add APPLE");
    inv.add("SHIRT", "T-shirt", 1_500, Category::Clothing)
        .expect("add SHIRT");
    inv
}

#[test]
fn new_inventory_is_empty() {
    let inv = Inventory::new();
    assert!(inv.is_empty());
    assert_eq!(inv.len(), 0);
    assert_eq!(inv.total_value_cents(), 0);
    assert_eq!(inv.count_in(Category::Electronics), 0);
    assert_eq!(inv.quantity_of("TV"), None);
    assert!(inv.get("TV").is_none());
}

#[test]
fn add_registers_item_with_zero_quantity() {
    let inv = sample();
    let item = inv.get("TV").expect("TV exists");
    assert_eq!(item.sku(), "TV");
    assert_eq!(item.name(), "Television");
    assert_eq!(item.price_cents(), 50_000);
    assert_eq!(item.quantity(), 0);
    assert_eq!(item.category(), Category::Electronics);
    assert_eq!(inv.quantity_of("TV"), Some(0));
    assert_eq!(inv.len(), 3);
}

#[test]
fn add_accepts_owned_and_borrowed_strings() {
    let mut inv = Inventory::new();
    let sku = String::from("OWNED");
    inv.add(sku, String::from("Owned"), 1, Category::Grocery)
        .expect("add owned");
    inv.add("BORROWED", "Borrowed", 1, Category::Grocery)
        .expect("add borrowed");
    let lookup = String::from("OWNED");
    assert_eq!(inv.quantity_of(&lookup), Some(0));
}

#[test]
fn add_duplicate_sku_fails_and_keeps_original() {
    let mut inv = sample();
    inv.restock("TV", 2).expect("restock");
    let err = inv
        .add("TV", "Other", 1, Category::Grocery)
        .expect_err("duplicate must fail");
    assert!(err.is_duplicate_sku());
    assert!(!err.is_unknown_sku());
    assert_eq!(err.sku(), "TV");

    let item = inv.get("TV").expect("TV exists");
    assert_eq!(item.name(), "Television");
    assert_eq!(item.quantity(), 2);
    assert_eq!(item.category(), Category::Electronics);
    assert_eq!(inv.len(), 3);
}

#[test]
fn skus_are_case_sensitive() {
    let mut inv = sample();
    inv.add("tv", "lowercase", 1, Category::Electronics)
        .expect("distinct sku");
    assert_eq!(inv.len(), 4);
}

#[test]
fn restock_increases_quantity() {
    let mut inv = sample();
    inv.restock("APPLE", 10).expect("restock");
    inv.restock("APPLE", 5).expect("restock");
    assert_eq!(inv.quantity_of("APPLE"), Some(15));
}

#[test]
fn restock_unknown_sku_fails() {
    let mut inv = sample();
    let err = inv.restock("NOPE", 1).expect_err("unknown");
    assert!(err.is_unknown_sku());
    assert_eq!(err.sku(), "NOPE");
    assert_eq!(inv.len(), 3);
    assert!(inv.get("NOPE").is_none());
}

#[test]
fn restock_quantity_overflow_fails_and_changes_nothing() {
    let mut inv = sample();
    inv.restock("APPLE", u32::MAX).expect("fits");
    let before = inv.total_value_cents();
    let err = inv.restock("APPLE", 1).expect_err("overflow");
    assert!(err.is_overflow());
    assert_eq!(inv.quantity_of("APPLE"), Some(u32::MAX));
    assert_eq!(inv.total_value_cents(), before);
}

#[test]
fn restock_value_overflow_fails_and_changes_nothing() {
    let mut inv = Inventory::new();
    inv.add("GOLD", "Gold bar", u64::MAX / 2, Category::Electronics)
        .expect("add");
    inv.restock("GOLD", 2).expect("fits");
    let err = inv.restock("GOLD", 1).expect_err("value overflow");
    assert!(err.is_overflow());
    assert_eq!(inv.quantity_of("GOLD"), Some(2));
    assert_eq!(inv.total_value_cents(), (u64::MAX / 2) * 2);
}

#[test]
fn sell_decreases_quantity() {
    let mut inv = sample();
    inv.restock("SHIRT", 10).expect("restock");
    inv.sell("SHIRT", 4).expect("sell");
    assert_eq!(inv.quantity_of("SHIRT"), Some(6));
    inv.sell("SHIRT", 6).expect("sell all");
    assert_eq!(inv.quantity_of("SHIRT"), Some(0));
}

#[test]
fn sell_more_than_stock_fails_and_changes_nothing() {
    let mut inv = sample();
    inv.restock("SHIRT", 3).expect("restock");
    let before = inv.total_value_cents();
    let err = inv.sell("SHIRT", 4).expect_err("insufficient");
    assert!(err.is_insufficient_stock());
    assert_eq!(err.requested(), Some(4));
    assert_eq!(err.available(), Some(3));
    assert_eq!(inv.quantity_of("SHIRT"), Some(3));
    assert_eq!(inv.total_value_cents(), before);
}

#[test]
fn sell_unknown_sku_fails() {
    let mut inv = sample();
    let err = inv.sell("NOPE", 1).expect_err("unknown");
    assert!(err.is_unknown_sku());
    assert_eq!(err.requested(), None);
    assert_eq!(inv.len(), 3);
}

#[test]
fn zero_quantity_operations_succeed() {
    let mut inv = sample();
    inv.restock("TV", 0).expect("restock 0");
    inv.sell("TV", 0).expect("sell 0");
    assert_eq!(inv.quantity_of("TV"), Some(0));
}

#[test]
fn total_value_sums_price_times_quantity() {
    let mut inv = sample();
    inv.restock("TV", 2).expect("restock");
    inv.restock("APPLE", 100).expect("restock");
    inv.restock("SHIRT", 3).expect("restock");
    assert_eq!(inv.total_value_cents(), 2 * 50_000 + 100 * 50 + 3 * 1_500);

    inv.sell("APPLE", 40).expect("sell");
    assert_eq!(inv.total_value_cents(), 2 * 50_000 + 60 * 50 + 3 * 1_500);

    let recomputed: u64 = inv
        .iter()
        .map(|i| i.price_cents() * u64::from(i.quantity()))
        .sum();
    assert_eq!(inv.total_value_cents(), recomputed);
}

#[test]
fn count_in_counts_items_not_units() {
    let mut inv = sample();
    inv.add("RADIO", "Radio", 2_000, Category::Electronics)
        .expect("add");
    inv.restock("TV", 50).expect("restock");
    assert_eq!(inv.count_in(Category::Electronics), 2);
    assert_eq!(inv.count_in(Category::Grocery), 1);
    assert_eq!(inv.count_in(Category::Clothing), 1);
}

#[test]
fn iter_visits_every_item() {
    let inv = sample();
    let mut skus: Vec<&str> = (&inv).into_iter().map(stockroom::Item::sku).collect();
    skus.sort_unstable();
    assert_eq!(skus, ["APPLE", "SHIRT", "TV"]);
    assert_eq!(inv.iter().len(), 3);
}

#[test]
fn errors_display_meaningful_messages() {
    let mut inv = sample();
    let dup = inv.add("TV", "x", 1, Category::Grocery).expect_err("dup");
    assert_eq!(dup.to_string(), "an item with SKU `TV` already exists");
    let unknown = inv.sell("NOPE", 1).expect_err("unknown");
    assert_eq!(unknown.to_string(), "no item with SKU `NOPE` exists");
    let short = inv.sell("TV", 2).expect_err("short");
    assert_eq!(short.to_string(), "cannot sell 2 of `TV`: only 0 in stock");
}

#[test]
fn category_displays_name() {
    assert_eq!(Category::Electronics.to_string(), "Electronics");
    assert_eq!(Category::Grocery.to_string(), "Grocery");
    assert_eq!(Category::Clothing.to_string(), "Clothing");
}

#[test]
fn public_types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<Inventory>();
    assert_send_sync::<InventoryError>();
    assert_send_sync::<Category>();
    assert_send_sync::<stockroom::Item>();
}

#[test]
fn error_works_with_question_mark_into_box_dyn_error() -> Result<(), Box<dyn std::error::Error>> {
    let mut inv = Inventory::new();
    inv.add("X", "x", 1, Category::Grocery)?;
    inv.restock("X", 1)?;
    assert!(inv.sell("X", 2).is_err());
    Ok(())
}
