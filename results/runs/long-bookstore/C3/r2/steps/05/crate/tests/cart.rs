//! Tests for the shopping cart.

use bookshop::{Cart, CartLine, Catalog, Isbn};

fn isbn(text: &str) -> Isbn {
    Isbn::parse(text).unwrap()
}

const A: &str = "9780306406157";
const B: &str = "9781861972712";
const C: &str = "9780140449136";

fn lines(cart: &Cart) -> Vec<(String, u32)> {
    cart.lines()
        .iter()
        .map(|l| (l.isbn().to_string(), l.quantity()))
        .collect()
}

fn catalog() -> Catalog {
    let mut catalog = Catalog::new();
    catalog.add(isbn(A), "Signals", "Ann", 2_499).unwrap();
    catalog.add(isbn(B), "Noise", "Bob", 1_000).unwrap();
    catalog
}

#[test]
fn new_cart_is_empty() {
    let cart = Cart::new();
    assert!(cart.is_empty());
    assert_eq!(cart.item_count(), 0);
    assert!(cart.lines().is_empty());
    assert_eq!(cart.subtotal_cents(&Catalog::new()).unwrap(), 0);
}

#[test]
fn adding_same_isbn_accumulates_on_one_line() {
    let mut cart = Cart::new();
    cart.add(isbn(A), 2);
    cart.add(isbn("978-0-306-40615-7"), 3);
    assert_eq!(lines(&cart), [(A.to_owned(), 5)]);
    assert_eq!(cart.item_count(), 5);
    assert_eq!(cart.quantity(&isbn(A)), 5);
}

#[test]
fn lines_keep_first_added_order() {
    let mut cart = Cart::new();
    cart.add(isbn(B), 1);
    cart.add(isbn(A), 1);
    cart.add(isbn(C), 1);
    cart.add(isbn(B), 4);
    assert_eq!(
        lines(&cart),
        [(B.to_owned(), 5), (A.to_owned(), 1), (C.to_owned(), 1)]
    );
    assert_eq!(cart.item_count(), 7);
    assert_eq!(cart.lines().iter().map(CartLine::quantity).sum::<u32>(), 7);
}

#[test]
fn adding_zero_copies_does_nothing() {
    let mut cart = Cart::new();
    cart.add(isbn(A), 0);
    assert!(cart.is_empty());
    cart.add(isbn(B), 1);
    cart.add(isbn(B), 0);
    assert_eq!(lines(&cart), [(B.to_owned(), 1)]);
}

#[test]
fn remove_drops_whole_line() {
    let mut cart = Cart::new();
    cart.add(isbn(A), 3);
    cart.add(isbn(B), 2);
    assert!(cart.remove(&isbn(A)));
    assert_eq!(lines(&cart), [(B.to_owned(), 2)]);
    assert_eq!(cart.item_count(), 2);
    assert_eq!(cart.quantity(&isbn(A)), 0);
}

#[test]
fn removing_absent_isbn_is_harmless() {
    let mut cart = Cart::new();
    cart.add(isbn(A), 1);
    assert!(!cart.remove(&isbn(B)));
    assert_eq!(lines(&cart), [(A.to_owned(), 1)]);
}

#[test]
fn re_adding_after_remove_goes_to_end() {
    let mut cart = Cart::new();
    cart.add(isbn(A), 1);
    cart.add(isbn(B), 1);
    cart.remove(&isbn(A));
    cart.add(isbn(A), 2);
    assert_eq!(lines(&cart), [(B.to_owned(), 1), (A.to_owned(), 2)]);
}

#[test]
fn subtotal_is_price_times_quantity() {
    let mut cart = Cart::new();
    cart.add(isbn(A), 2);
    cart.add(isbn(B), 3);
    assert_eq!(
        cart.subtotal_cents(&catalog()).unwrap(),
        2 * 2_499 + 3 * 1_000
    );
}

#[test]
fn subtotal_reports_all_missing_isbns() {
    let mut cart = Cart::new();
    cart.add(isbn(C), 1);
    cart.add(isbn(A), 1);
    let missing = isbn("9791090636071");
    cart.add(missing, 1);

    let err = cart.subtotal_cents(&catalog()).unwrap_err();
    assert!(err.is_missing());
    assert!(!err.is_overflow());
    assert_eq!(err.missing(), [isbn(C), missing]);
    let message = err.to_string();
    assert!(message.contains(C) && message.contains("9791090636071"));
    assert!(!message.contains(A));
}

#[test]
fn subtotal_overflow_is_an_error() {
    let mut catalog = Catalog::new();
    catalog
        .add(isbn(A), "Pricey", "Ann", u64::MAX / 2 + 1)
        .unwrap();
    let mut cart = Cart::new();
    cart.add(isbn(A), 2);
    let err = cart.subtotal_cents(&catalog).unwrap_err();
    assert!(err.is_overflow());
    assert!(err.missing().is_empty());
}

#[test]
fn subtotal_overflow_across_lines_is_an_error() {
    let mut catalog = Catalog::new();
    catalog.add(isbn(A), "One", "Ann", u64::MAX).unwrap();
    catalog.add(isbn(B), "Two", "Bob", 1).unwrap();
    let mut cart = Cart::new();
    cart.add(isbn(A), 1);
    assert_eq!(cart.subtotal_cents(&catalog).unwrap(), u64::MAX);
    cart.add(isbn(B), 1);
    assert!(cart.subtotal_cents(&catalog).unwrap_err().is_overflow());
}

#[test]
fn missing_isbn_takes_precedence_over_overflow() {
    let mut catalog = Catalog::new();
    catalog.add(isbn(A), "Pricey", "Ann", u64::MAX).unwrap();
    let mut cart = Cart::new();
    cart.add(isbn(A), 2);
    cart.add(isbn(B), 1);
    let err = cart.subtotal_cents(&catalog).unwrap_err();
    assert!(err.is_missing());
    assert_eq!(err.missing(), [isbn(B)]);
}

#[test]
fn item_count_can_reach_u32_max() {
    let mut cart = Cart::new();
    cart.add(isbn(A), u32::MAX - 1);
    cart.add(isbn(B), 1);
    assert_eq!(cart.item_count(), u32::MAX);
    cart.remove(&isbn(A));
    assert_eq!(cart.item_count(), 1);
}

#[test]
#[should_panic(expected = "cart overflow")]
fn exceeding_u32_max_copies_panics() {
    let mut cart = Cart::new();
    cart.add(isbn(A), u32::MAX);
    cart.add(isbn(B), 1);
}
