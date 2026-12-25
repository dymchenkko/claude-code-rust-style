#[macro_use]
mod support;

use stockroom::{Category, Inventory};

fn sample() -> Inventory {
    let mut inv = v!(Inventory::new());
    let _ = v!(inv.add("TV-1", "Television", 49_900, Category::Electronics));
    let _ = v!(inv.add("APL", "Apple", 50, Category::Grocery));
    let _ = v!(inv.add("BAN", "Banana", 30, Category::Grocery));
    inv
}

#[test]
fn restock_sell_and_value() {
    let mut inv = sample();
    assert!(!failed!(inv.restock("TV-1", 2)));
    assert!(!failed!(inv.restock("APL", 10)));
    assert_eq!(inv.quantity_of("TV-1"), Some(2));
    assert_eq!(inv.total_value_cents(), 2 * 49_900 + 10 * 50);
    assert!(!failed!(inv.sell("APL", 4)));
    assert_eq!(inv.quantity_of("APL"), Some(6));
    assert_eq!(inv.quantity_of("NOPE"), None);
}

#[test]
fn failed_operations_change_nothing() {
    let mut inv = sample();
    let _ = inv.restock("BAN", 3);
    assert!(failed!(inv.sell("BAN", 4)));
    assert_eq!(inv.quantity_of("BAN"), Some(3));
    assert!(failed!(inv.sell("NOPE", 1)));
    assert!(failed!(inv.restock("NOPE", 1)));
    assert!(failed!(inv.add("APL", "Duplicate", 1, Category::Grocery)));
    assert_eq!(inv.count_in(Category::Grocery), 2);
}

#[test]
fn counts_by_category_and_owned_keys() {
    let inv = sample();
    assert_eq!(inv.count_in(Category::Grocery), 2);
    assert_eq!(inv.count_in(Category::Clothing), 0);
    let sku = String::from("TV-1");
    assert_eq!(inv.quantity_of(&sku), Some(0));
    assert!(!failed!(inv.get(&sku)));
    assert!(failed!(inv.get("NOPE")));
}
