//! Tests for stock tracking and checkout.

use bookshop::{Cart, Inventory, Isbn};

fn isbn(text: &str) -> Isbn {
    Isbn::parse(text).unwrap()
}

const A: &str = "9780306406157";
const B: &str = "9781861972712";
const C: &str = "9780140449136";

fn cart(items: &[(&str, u32)]) -> Cart {
    let mut cart = Cart::new();
    for &(text, quantity) in items {
        cart.add(isbn(text), quantity);
    }
    cart
}

fn stocked(items: &[(&str, u32)]) -> Inventory {
    let mut inventory = Inventory::new();
    for &(text, quantity) in items {
        inventory.restock(isbn(text), quantity);
    }
    inventory
}

#[test]
fn unknown_isbn_has_no_stock() {
    assert_eq!(Inventory::new().stock_of(&isbn(A)), 0);
}

#[test]
fn restock_accumulates() {
    let mut inventory = Inventory::new();
    inventory.restock(isbn(A), 3);
    inventory.restock(isbn("978-0-306-40615-7"), 4);
    inventory.restock(isbn(B), 0);
    assert_eq!(inventory.stock_of(&isbn(A)), 7);
    assert_eq!(inventory.stock_of(&isbn(B)), 0);
}

#[test]
fn restock_up_to_u32_max() {
    let mut inventory = Inventory::new();
    inventory.restock(isbn(A), u32::MAX - 1);
    inventory.restock(isbn(A), 1);
    assert_eq!(inventory.stock_of(&isbn(A)), u32::MAX);
}

#[test]
#[should_panic(expected = "stock overflow")]
fn restock_past_u32_max_panics() {
    let mut inventory = Inventory::new();
    inventory.restock(isbn(A), u32::MAX);
    inventory.restock(isbn(A), 1);
}

#[test]
fn checkout_removes_stock_and_lists_order() {
    let mut inventory = stocked(&[(A, 5), (B, 2), (C, 1)]);
    let cart = cart(&[(B, 2), (A, 3)]);

    let order = inventory.checkout(&cart).unwrap();
    let lines: Vec<_> = order
        .lines()
        .iter()
        .map(|l| (l.isbn().to_string(), l.quantity()))
        .collect();
    assert_eq!(lines, [(B.to_owned(), 2), (A.to_owned(), 3)]);
    assert_eq!(order.item_count(), 5);

    assert_eq!(inventory.stock_of(&isbn(A)), 2);
    assert_eq!(inventory.stock_of(&isbn(B)), 0);
    assert_eq!(inventory.stock_of(&isbn(C)), 1);
    assert_eq!(cart.item_count(), 5, "cart is untouched");
}

#[test]
fn shortage_leaves_stock_unchanged() {
    let mut inventory = stocked(&[(A, 5), (B, 1)]);
    let before = inventory.clone();
    let cart = cart(&[(A, 2), (B, 3)]);

    let err = inventory.checkout(&cart).unwrap_err();
    assert_eq!(inventory, before);
    let [short] = err.shortages() else {
        panic!("expected one shortage, got {:?}", err.shortages());
    };
    assert_eq!(short.isbn(), &isbn(B));
    assert_eq!(short.requested(), 3);
    assert_eq!(short.available(), 1);
    assert!(
        err.to_string()
            .contains(&format!("{B} requested 3, available 1"))
    );
}

#[test]
fn all_shortages_reported_in_cart_order() {
    let mut inventory = stocked(&[(A, 1), (B, 10)]);
    let cart = cart(&[(C, 1), (B, 2), (A, 4)]);
    let err = inventory.checkout(&cart).unwrap_err();
    let shortages: Vec<_> = err
        .shortages()
        .iter()
        .map(|s| (s.isbn().to_string(), s.requested(), s.available()))
        .collect();
    assert_eq!(shortages, [(C.to_owned(), 1, 0), (A.to_owned(), 4, 1)]);
    assert_eq!(inventory.stock_of(&isbn(B)), 10);
}

#[test]
fn exact_stock_is_enough() {
    let mut inventory = stocked(&[(A, 3)]);
    inventory.checkout(&cart(&[(A, 3)])).unwrap();
    assert_eq!(inventory.stock_of(&isbn(A)), 0);
    assert_eq!(
        inventory
            .checkout(&cart(&[(A, 1)]))
            .unwrap_err()
            .shortages()[0]
            .available(),
        0
    );
}

#[test]
fn repeated_checkouts_draw_down_stock() {
    let mut inventory = stocked(&[(A, 5)]);
    let cart = cart(&[(A, 2)]);
    inventory.checkout(&cart).unwrap();
    inventory.checkout(&cart).unwrap();
    let err = inventory.checkout(&cart).unwrap_err();
    assert_eq!(err.shortages()[0].available(), 1);
    assert_eq!(inventory.stock_of(&isbn(A)), 1);
}

#[test]
fn empty_cart_gives_empty_order() {
    let mut inventory = stocked(&[(A, 1)]);
    let order = inventory.checkout(&Cart::new()).unwrap();
    assert!(order.lines().is_empty());
    assert_eq!(order.item_count(), 0);
    assert_eq!(inventory.stock_of(&isbn(A)), 1);
}

#[test]
fn restock_after_selling_out() {
    let mut inventory = stocked(&[(A, 1)]);
    inventory.checkout(&cart(&[(A, 1)])).unwrap();
    inventory.restock(isbn(A), 2);
    assert_eq!(inventory.stock_of(&isbn(A)), 2);
}
