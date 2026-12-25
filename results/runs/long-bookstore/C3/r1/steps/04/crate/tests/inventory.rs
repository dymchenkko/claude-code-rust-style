//! Tests for stock tracking and checkout.

use bookshop::{Cart, Inventory, Isbn};

fn isbn(text: &str) -> Isbn {
    Isbn::parse(text).unwrap()
}

const A: &str = "9780306406157";
const B: &str = "9780262033848";
const C: &str = "9780131103627";

fn cart(items: &[(&str, u32)]) -> Cart {
    let mut cart = Cart::new();
    for &(text, quantity) in items {
        cart.add(isbn(text), quantity).unwrap();
    }
    cart
}

fn inventory(items: &[(&str, u32)]) -> Inventory {
    let mut inventory = Inventory::new();
    for &(text, quantity) in items {
        inventory.restock(isbn(text), quantity).unwrap();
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
    inventory.restock(isbn(A), 3).unwrap();
    inventory.restock(isbn("978-0-306-40615-7"), 4).unwrap();
    inventory.restock(isbn(A), 0).unwrap();
    assert_eq!(inventory.stock_of(&isbn(A)), 7);
    assert_eq!(inventory.stock_of(&isbn(B)), 0);
}

#[test]
fn restock_overflow_is_rejected_and_stock_unchanged() {
    let mut inventory = inventory(&[(A, u32::MAX - 1)]);
    inventory.restock(isbn(A), 1).unwrap();

    let err = inventory.restock(isbn(A), 1).unwrap_err();
    assert_eq!(err.isbn(), &isbn(A));
    assert_eq!(err.requested(), 1);
    assert_eq!(err.stock(), u32::MAX);
    assert_eq!(inventory.stock_of(&isbn(A)), u32::MAX);
}

#[test]
fn checkout_removes_stock_and_returns_order() {
    let mut inventory = inventory(&[(A, 5), (B, 2), (C, 9)]);
    let cart = cart(&[(B, 2), (A, 3)]);

    let order = inventory.checkout(&cart).unwrap();

    assert_eq!(inventory.stock_of(&isbn(A)), 2);
    assert_eq!(inventory.stock_of(&isbn(B)), 0);
    assert_eq!(inventory.stock_of(&isbn(C)), 9);

    let lines: Vec<(Isbn, u32)> = order.lines().map(|(i, q)| (*i, q)).collect();
    assert_eq!(lines, [(isbn(B), 2), (isbn(A), 3)]);
    assert_eq!(order.item_count(), 5);
    assert_eq!(order.quantity(&isbn(A)), 3);
    assert_eq!(order.quantity(&isbn(C)), 0);
}

#[test]
fn checkout_leaves_cart_untouched() {
    let mut inventory = inventory(&[(A, 5)]);
    let cart = cart(&[(A, 2)]);
    let before = cart.clone();
    inventory.checkout(&cart).unwrap();
    assert_eq!(cart, before);
}

#[test]
fn shortage_reports_isbn_requested_and_available() {
    let mut inventory = inventory(&[(A, 5), (B, 1)]);
    let cart = cart(&[(A, 2), (B, 3)]);

    let err = inventory.checkout(&cart).unwrap_err();
    assert_eq!(err.isbn(), &isbn(B));
    assert_eq!(err.requested(), 3);
    assert_eq!(err.available(), 1);

    let msg = err.to_string();
    assert!(
        msg.contains(B) && msg.contains('3') && msg.contains('1'),
        "{msg}"
    );
}

#[test]
fn failed_checkout_removes_nothing() {
    // A is listed first and has enough stock; it must not be deducted
    // when B turns out to be short.
    let mut inventory = inventory(&[(A, 5), (B, 1)]);
    let before = inventory.clone();

    inventory.checkout(&cart(&[(A, 2), (B, 3)])).unwrap_err();

    assert_eq!(inventory, before);
    assert_eq!(inventory.stock_of(&isbn(A)), 5);
}

#[test]
fn isbn_never_stocked_is_short_with_zero_available() {
    let mut inventory = inventory(&[(A, 5)]);
    let err = inventory.checkout(&cart(&[(C, 1)])).unwrap_err();
    assert_eq!(err.isbn(), &isbn(C));
    assert_eq!(err.available(), 0);
}

#[test]
fn first_short_isbn_in_cart_order_is_reported() {
    let mut inventory = inventory(&[(A, 1), (B, 1)]);
    let err = inventory.checkout(&cart(&[(B, 2), (A, 2)])).unwrap_err();
    assert_eq!(err.isbn(), &isbn(B));
}

#[test]
fn exact_stock_can_be_bought() {
    let mut inventory = inventory(&[(A, 3)]);
    inventory.checkout(&cart(&[(A, 3)])).unwrap();
    assert_eq!(inventory.stock_of(&isbn(A)), 0);

    // Nothing left for a second identical checkout.
    let err = inventory.checkout(&cart(&[(A, 1)])).unwrap_err();
    assert_eq!(err.available(), 0);
}

#[test]
fn sold_out_isbn_can_be_restocked() {
    let mut inventory = inventory(&[(A, 1)]);
    inventory.checkout(&cart(&[(A, 1)])).unwrap();
    inventory.restock(isbn(A), 4).unwrap();
    assert_eq!(inventory.stock_of(&isbn(A)), 4);
}

#[test]
fn empty_cart_checks_out_to_empty_order() {
    let mut inventory = inventory(&[(A, 1)]);
    let order = inventory.checkout(&Cart::new()).unwrap();
    assert!(order.is_empty());
    assert_eq!(order.item_count(), 0);
    assert_eq!(inventory.stock_of(&isbn(A)), 1);
}
