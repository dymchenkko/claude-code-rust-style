//! Tests for stock tracking and checkout.

use bookshop::{Cart, Inventory, Isbn, Order};

fn isbn(text: &str) -> Isbn {
    Isbn::parse(text).unwrap()
}

fn a() -> Isbn {
    isbn("9780306406157")
}
fn b() -> Isbn {
    isbn("9780131103627")
}
fn c() -> Isbn {
    isbn("9781593278281")
}

fn cart(items: &[(Isbn, u32)]) -> Cart {
    let mut cart = Cart::new();
    for &(isbn, quantity) in items {
        cart.add(isbn, quantity).unwrap();
    }
    cart
}

fn inventory(items: &[(Isbn, u32)]) -> Inventory {
    let mut inventory = Inventory::new();
    for &(isbn, quantity) in items {
        inventory.restock(isbn, quantity).unwrap();
    }
    inventory
}

fn lines(order: &Order) -> Vec<(Isbn, u32)> {
    order.lines().map(|l| (*l.isbn(), l.quantity())).collect()
}

#[test]
fn unknown_isbn_has_zero_stock() {
    assert_eq!(Inventory::new().stock_of(&a()), 0);
}

#[test]
fn restock_accumulates() {
    let mut inv = Inventory::new();
    inv.restock(a(), 3).unwrap();
    inv.restock(a(), 4).unwrap();
    inv.restock(b(), 0).unwrap();
    assert_eq!(inv.stock_of(&a()), 7);
    assert_eq!(inv.stock_of(&b()), 0);
}

#[test]
fn restock_beyond_u32_max_fails_and_keeps_stock() {
    let mut inv = inventory(&[(a(), u32::MAX - 1)]);
    inv.restock(a(), 1).unwrap();
    let err = inv.restock(a(), 1).unwrap_err();
    assert_eq!(err.isbn(), &a());
    assert_eq!(err.quantity(), 1);
    assert_eq!(err.current(), u32::MAX);
    assert_eq!(inv.stock_of(&a()), u32::MAX);
}

#[test]
fn checkout_removes_stock_and_returns_order_in_cart_order() {
    let mut inv = inventory(&[(a(), 5), (b(), 2), (c(), 1)]);
    let cart = cart(&[(c(), 1), (a(), 3)]);

    let order = inv.checkout(&cart).unwrap();
    assert_eq!(lines(&order), [(c(), 1), (a(), 3)]);
    assert_eq!(order.item_count(), 4);

    assert_eq!(inv.stock_of(&a()), 2);
    assert_eq!(inv.stock_of(&b()), 2);
    assert_eq!(inv.stock_of(&c()), 0);
}

#[test]
fn checkout_can_take_exactly_all_stock_then_restock() {
    let mut inv = inventory(&[(a(), 2)]);
    inv.checkout(&cart(&[(a(), 2)])).unwrap();
    assert_eq!(inv.stock_of(&a()), 0);
    inv.restock(a(), 1).unwrap();
    assert_eq!(inv.stock_of(&a()), 1);
}

#[test]
fn checkout_does_not_change_cart() {
    let mut inv = inventory(&[(a(), 5)]);
    let cart = cart(&[(a(), 2)]);
    inv.checkout(&cart).unwrap();
    assert_eq!(cart.quantity(&a()), 2);
}

#[test]
fn short_stock_reports_details_and_removes_nothing() {
    let mut inv = inventory(&[(a(), 5), (b(), 1)]);
    let before = inv.clone();
    // `a` would be satisfiable, so a partial checkout would change its stock.
    let cart = cart(&[(a(), 3), (b(), 4)]);

    let err = inv.checkout(&cart).unwrap_err();
    assert_eq!(err.isbn(), &b());
    assert_eq!(err.requested(), 4);
    assert_eq!(err.available(), 1);
    assert_eq!(
        err.to_string(),
        "not enough stock of 9780131103627: requested 4, available 1"
    );
    assert_eq!(inv, before);
}

#[test]
fn isbn_never_stocked_is_short_with_zero_available() {
    let mut inv = inventory(&[(a(), 5)]);
    let err = inv.checkout(&cart(&[(a(), 1), (c(), 2)])).unwrap_err();
    assert_eq!(err.isbn(), &c());
    assert_eq!((err.requested(), err.available()), (2, 0));
    assert_eq!(inv.stock_of(&a()), 5);
}

#[test]
fn first_short_isbn_in_cart_order_is_reported() {
    let mut inv = Inventory::new();
    let err = inv.checkout(&cart(&[(c(), 1), (a(), 1)])).unwrap_err();
    assert_eq!(err.isbn(), &c());
}

#[test]
fn empty_cart_checks_out_to_empty_order() {
    let mut inv = inventory(&[(a(), 1)]);
    let order = inv.checkout(&Cart::new()).unwrap();
    assert!(order.is_empty());
    assert_eq!(order.item_count(), 0);
    assert_eq!(inv.stock_of(&a()), 1);
}
