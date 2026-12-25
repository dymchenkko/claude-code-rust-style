//! Tests for the shopping cart.

use bookshop::{Cart, Catalog, Isbn};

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

fn lines(cart: &Cart) -> Vec<(Isbn, u32)> {
    cart.lines().map(|l| (*l.isbn(), l.quantity())).collect()
}

fn catalog() -> Catalog {
    let mut catalog = Catalog::new();
    catalog.add(a(), "A", "X", 1_000).unwrap();
    catalog.add(b(), "B", "Y", 250).unwrap();
    catalog.add(c(), "C", "Z", 3).unwrap();
    catalog
}

#[test]
fn new_cart_is_empty() {
    let cart = Cart::new();
    assert!(cart.is_empty());
    assert_eq!(cart.item_count(), 0);
    assert_eq!(cart.lines().len(), 0);
    assert_eq!(cart.subtotal_cents(&Catalog::new()).unwrap(), 0);
}

#[test]
fn adding_same_isbn_accumulates_and_keeps_position() {
    let mut cart = Cart::new();
    cart.add(b(), 1).unwrap();
    cart.add(a(), 2).unwrap();
    cart.add(b(), 4).unwrap();

    assert_eq!(lines(&cart), [(b(), 5), (a(), 2)]);
    assert_eq!(cart.quantity(&b()), 5);
    assert_eq!(cart.item_count(), 7);
}

#[test]
fn lines_follow_first_added_order_not_isbn_order() {
    let mut cart = Cart::new();
    for id in [c(), a(), b()] {
        cart.add(id, 1).unwrap();
    }
    assert_eq!(lines(&cart), [(c(), 1), (a(), 1), (b(), 1)]);
}

#[test]
fn adding_zero_creates_no_line() {
    let mut cart = Cart::new();
    cart.add(a(), 0).unwrap();
    assert!(cart.is_empty());
}

#[test]
fn remove_drops_whole_line_and_keeps_order() {
    let mut cart = Cart::new();
    cart.add(a(), 1).unwrap();
    cart.add(b(), 3).unwrap();
    cart.add(c(), 2).unwrap();

    assert_eq!(cart.remove(&b()), Some(3));
    assert_eq!(lines(&cart), [(a(), 1), (c(), 2)]);
    assert_eq!(cart.item_count(), 3);
    assert_eq!(cart.quantity(&b()), 0);
}

#[test]
fn remove_of_absent_isbn_is_a_no_op() {
    let mut cart = Cart::new();
    cart.add(a(), 1).unwrap();
    assert_eq!(cart.remove(&b()), None);
    assert_eq!(lines(&cart), [(a(), 1)]);
}

#[test]
fn readding_after_remove_goes_to_the_end() {
    let mut cart = Cart::new();
    cart.add(a(), 1).unwrap();
    cart.add(b(), 1).unwrap();
    cart.remove(&a());
    cart.add(a(), 2).unwrap();
    assert_eq!(lines(&cart), [(b(), 1), (a(), 2)]);
}

#[test]
fn total_copies_may_reach_but_not_exceed_u32_max() {
    let mut cart = Cart::new();
    cart.add(a(), u32::MAX - 1).unwrap();
    cart.add(b(), 1).unwrap();
    assert_eq!(cart.item_count(), u32::MAX);

    let err = cart.add(c(), 1).unwrap_err();
    assert_eq!(err.isbn(), &c());
    assert_eq!(err.quantity(), 1);
    cart.add(a(), 1).unwrap_err();

    assert_eq!(lines(&cart), [(a(), u32::MAX - 1), (b(), 1)]);
}

#[test]
fn subtotal_sums_price_times_quantity() {
    let mut cart = Cart::new();
    cart.add(a(), 2).unwrap();
    cart.add(b(), 3).unwrap();
    cart.add(c(), 1).unwrap();
    // 2 * 1000 + 3 * 250 + 1 * 3
    assert_eq!(cart.subtotal_cents(&catalog()).unwrap(), 2_753);
}

#[test]
fn subtotal_reports_the_unknown_isbn() {
    let unknown = isbn("978-1-4028-9462-6");
    let mut cart = Cart::new();
    cart.add(a(), 1).unwrap();
    cart.add(unknown, 1).unwrap();

    let err = cart.subtotal_cents(&catalog()).unwrap_err();
    assert!(err.is_unknown_isbn());
    assert!(!err.is_overflow());
    assert_eq!(err.isbn(), Some(&unknown));
    assert!(err.to_string().contains("9781402894626"));
}

#[test]
fn subtotal_reports_first_unknown_isbn_in_line_order() {
    let mut cart = Cart::new();
    cart.add(c(), 1).unwrap();
    cart.add(a(), 1).unwrap();
    let err = cart.subtotal_cents(&Catalog::new()).unwrap_err();
    assert_eq!(err.isbn(), Some(&c()));
}

#[test]
fn subtotal_overflow_is_an_error() {
    let mut catalog = Catalog::new();
    catalog.add(a(), "A", "X", u64::MAX / 2 + 1).unwrap();
    let mut cart = Cart::new();
    cart.add(a(), 2).unwrap();

    let err = cart.subtotal_cents(&catalog).unwrap_err();
    assert!(err.is_overflow());
    assert_eq!(err.isbn(), None);
}

#[test]
fn unknown_isbn_takes_precedence_over_overflow() {
    let unknown = isbn("9781402894626");
    let mut catalog = Catalog::new();
    catalog.add(a(), "A", "X", u64::MAX).unwrap();
    let mut cart = Cart::new();
    cart.add(a(), 2).unwrap();
    cart.add(unknown, 1).unwrap();

    let err = cart.subtotal_cents(&catalog).unwrap_err();
    assert_eq!(err.isbn(), Some(&unknown));
}
