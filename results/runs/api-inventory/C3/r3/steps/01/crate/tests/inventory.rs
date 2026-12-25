//! Integration tests for the public `stockroom` API.

use stockroom::{Category, Error, Inventory};

fn shop() -> Inventory {
    let mut inv = Inventory::new();
    inv.add("TV", "Television", 50_000, Category::Electronics)
        .unwrap();
    inv.add("PHONE", "Phone", 30_000, Category::Electronics)
        .unwrap();
    inv.add("APPLE", "Apple", 50, Category::Grocery).unwrap();
    inv
}

#[test]
fn new_inventory_is_empty() {
    let inv = Inventory::new();
    assert!(inv.is_empty());
    assert_eq!(inv.total_value_cents(), 0);
    assert_eq!(inv.count_in(Category::Grocery), 0);
    assert_eq!(inv.quantity_of("X"), None);
    assert!(inv.get("X").is_none());
}

#[test]
fn added_item_is_readable_with_zero_quantity() {
    let inv = shop();
    let item = inv.get("TV").unwrap();
    assert_eq!(item.sku(), "TV");
    assert_eq!(item.name(), "Television");
    assert_eq!(item.price_cents(), 50_000);
    assert_eq!(item.quantity(), 0);
    assert_eq!(item.category(), Category::Electronics);
    assert_eq!(inv.quantity_of("TV"), Some(0));
    assert_eq!(inv.len(), 3);
}

#[test]
fn add_accepts_owned_strings() {
    let mut inv = Inventory::new();
    let sku = String::from("SOCK");
    inv.add(sku.clone(), String::from("Sock"), 300, Category::Clothing)
        .unwrap();
    assert_eq!(inv.quantity_of(&sku), Some(0));
}

#[test]
fn duplicate_sku_is_rejected_and_original_kept() {
    let mut inv = shop();
    let err = inv
        .add("TV", "Other name", 1, Category::Clothing)
        .unwrap_err();
    assert!(err.is_duplicate_sku());
    assert_eq!(err.sku(), "TV");

    let item = inv.get("TV").unwrap();
    assert_eq!(item.name(), "Television");
    assert_eq!(item.category(), Category::Electronics);
    assert_eq!(inv.len(), 3);
}

#[test]
fn skus_are_case_sensitive() {
    let mut inv = shop();
    inv.add("tv", "Toy TV", 10, Category::Electronics).unwrap();
    assert_eq!(inv.len(), 4);
}

#[test]
fn restock_accumulates() {
    let mut inv = shop();
    inv.restock("APPLE", 10).unwrap();
    inv.restock("APPLE", 5).unwrap();
    assert_eq!(inv.quantity_of("APPLE"), Some(15));
}

#[test]
fn restock_unknown_sku_fails() {
    let mut inv = shop();
    let err = inv.restock("PEAR", 1).unwrap_err();
    assert!(err.is_unknown_sku());
    assert_eq!(err.sku(), "PEAR");
    assert!(inv.get("PEAR").is_none());
}

#[test]
fn sell_decreases_quantity_down_to_zero() {
    let mut inv = shop();
    inv.restock("TV", 3).unwrap();
    inv.sell("TV", 2).unwrap();
    assert_eq!(inv.quantity_of("TV"), Some(1));
    inv.sell("TV", 1).unwrap();
    assert_eq!(inv.quantity_of("TV"), Some(0));
}

#[test]
fn overselling_fails_and_changes_nothing() {
    let mut inv = shop();
    inv.restock("TV", 3).unwrap();
    let value_before = inv.total_value_cents();

    let err = inv.sell("TV", 4).unwrap_err();
    assert!(err.is_insufficient_stock());
    assert_eq!(err.sku(), "TV");
    assert_eq!(err.available(), Some(3));
    assert_eq!(err.requested(), Some(4));

    assert_eq!(inv.quantity_of("TV"), Some(3));
    assert_eq!(inv.total_value_cents(), value_before);
}

#[test]
fn selling_unknown_sku_fails() {
    let mut inv = shop();
    let err = inv.sell("PEAR", 1).unwrap_err();
    assert!(err.is_unknown_sku());
    assert_eq!(err.available(), None);
    assert!(inv.get("PEAR").is_none());
}

#[test]
fn selling_zero_from_empty_stock_succeeds() {
    let mut inv = shop();
    inv.sell("APPLE", 0).unwrap();
    assert_eq!(inv.quantity_of("APPLE"), Some(0));
}

#[test]
fn total_value_sums_price_times_quantity() {
    let mut inv = shop();
    inv.restock("TV", 2).unwrap();
    inv.restock("PHONE", 1).unwrap();
    inv.restock("APPLE", 100).unwrap();
    assert_eq!(inv.total_value_cents(), 2 * 50_000 + 30_000 + 100 * 50);

    inv.sell("TV", 1).unwrap();
    inv.sell("APPLE", 100).unwrap();
    assert_eq!(inv.total_value_cents(), 50_000 + 30_000);
}

#[test]
fn total_value_matches_items_after_mixed_operations() {
    let mut inv = shop();
    let ops: [(&str, i64); 8] = [
        ("TV", 4),
        ("APPLE", 1_000),
        ("TV", -3),
        ("PHONE", 7),
        ("APPLE", -999),
        ("PHONE", -7),
        ("TV", 10),
        ("APPLE", -5), // fails: only 1 in stock
    ];
    for (sku, delta) in ops {
        let qty = u32::try_from(delta.unsigned_abs()).unwrap();
        let _ = if delta >= 0 {
            inv.restock(sku, qty)
        } else {
            inv.sell(sku, qty)
        };
    }

    let recomputed: u64 = inv
        .iter()
        .map(|item| item.price_cents() * u64::from(item.quantity()))
        .sum();
    assert_eq!(inv.total_value_cents(), recomputed);
    assert_eq!(inv.quantity_of("TV"), Some(11));
    assert_eq!(inv.quantity_of("APPLE"), Some(1));
}

#[test]
fn count_in_counts_items_not_units() {
    let mut inv = shop();
    inv.restock("APPLE", 500).unwrap();
    assert_eq!(inv.count_in(Category::Electronics), 2);
    assert_eq!(inv.count_in(Category::Grocery), 1);
    assert_eq!(inv.count_in(Category::Clothing), 0);
}

#[test]
fn restock_quantity_overflow_fails_and_changes_nothing() {
    let mut inv = Inventory::new();
    inv.add("BOLT", "Bolt", 0, Category::Grocery).unwrap();
    inv.restock("BOLT", u32::MAX).unwrap();

    let err = inv.restock("BOLT", 1).unwrap_err();
    assert!(err.is_overflow());
    assert_eq!(inv.quantity_of("BOLT"), Some(u32::MAX));
}

#[test]
fn restock_value_overflow_fails_and_changes_nothing() {
    let mut inv = Inventory::new();
    inv.add("GOLD", "Gold bar", u64::MAX / 2, Category::Grocery)
        .unwrap();
    inv.restock("GOLD", 2).unwrap();
    assert_eq!(inv.total_value_cents(), u64::MAX - 1);

    let err = inv.restock("GOLD", 1).unwrap_err();
    assert!(err.is_overflow());
    assert_eq!(inv.quantity_of("GOLD"), Some(2));
    assert_eq!(inv.total_value_cents(), u64::MAX - 1);

    // Value overflow from a different item is caught as well.
    inv.add("PIN", "Pin", 2, Category::Clothing).unwrap();
    assert!(inv.restock("PIN", 1).unwrap_err().is_overflow());
    assert_eq!(inv.quantity_of("PIN"), Some(0));
}

#[test]
fn iter_visits_every_item_once() {
    let inv = shop();
    let mut skus: Vec<&str> = inv.iter().map(stockroom::Item::sku).collect();
    skus.sort_unstable();
    assert_eq!(skus, ["APPLE", "PHONE", "TV"]);
    assert_eq!(inv.iter().len(), 3);
    assert_eq!((&inv).into_iter().count(), 3);
}

#[test]
fn errors_display_the_cause() {
    let mut inv = shop();
    inv.restock("TV", 1).unwrap();
    let err: Error = inv.sell("TV", 2).unwrap_err();
    let message = err.to_string();
    assert!(message.contains("TV"), "{message}");
    assert!(message.contains('1') && message.contains('2'), "{message}");

    // Usable as a boxed std error by callers.
    let boxed: Box<dyn std::error::Error> = Box::new(err);
    assert!(!boxed.to_string().is_empty());
}

#[test]
fn types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Inventory>();
    assert_send_sync::<Error>();
}
