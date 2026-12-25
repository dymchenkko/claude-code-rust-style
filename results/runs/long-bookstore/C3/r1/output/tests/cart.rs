//! Tests for the shopping cart.

use bookshop::{Cart, Catalog, Isbn};

fn isbn(text: &str) -> Isbn {
    Isbn::parse(text).unwrap()
}

const A: &str = "9780306406157";
const B: &str = "9780262033848";
const C: &str = "9780131103627";

fn catalog() -> Catalog {
    let mut catalog = Catalog::new();
    catalog.add(isbn(A), "Alpha", "Ann", 1_000).unwrap();
    catalog.add(isbn(B), "Beta", "Bob", 250).unwrap();
    catalog.add(isbn(C), "Gamma", "Cy", 3).unwrap();
    catalog
}

#[test]
fn new_cart_is_empty() {
    let cart = Cart::new();
    assert!(cart.is_empty());
    assert_eq!(cart.item_count(), 0);
    assert_eq!(cart.lines().count(), 0);
    assert_eq!(cart.subtotal_cents(&Catalog::new()).unwrap(), 0);
}

#[test]
fn adding_same_isbn_accumulates_quantity() {
    let mut cart = Cart::new();
    cart.add(isbn(A), 2).unwrap();
    cart.add(isbn("978-0-306-40615-7"), 3).unwrap();

    assert_eq!(cart.quantity(&isbn(A)), 5);
    assert_eq!(cart.item_count(), 5);
    assert_eq!(cart.lines().len(), 1);
}

#[test]
fn item_count_sums_all_lines() {
    let mut cart = Cart::new();
    cart.add(isbn(A), 2).unwrap();
    cart.add(isbn(B), 7).unwrap();
    cart.add(isbn(A), 1).unwrap();
    assert_eq!(cart.item_count(), 10);
}

#[test]
fn adding_zero_does_not_create_a_line() {
    let mut cart = Cart::new();
    cart.add(isbn(A), 0).unwrap();
    assert!(cart.is_empty());
    assert_eq!(cart.quantity(&isbn(A)), 0);
}

#[test]
fn lines_keep_first_added_order() {
    let mut cart = Cart::new();
    cart.add(isbn(C), 1).unwrap();
    cart.add(isbn(A), 1).unwrap();
    cart.add(isbn(B), 1).unwrap();
    cart.add(isbn(C), 4).unwrap(); // re-adding does not move C

    let lines: Vec<(Isbn, u32)> = cart.lines().map(|(i, q)| (*i, q)).collect();
    assert_eq!(lines, [(isbn(C), 5), (isbn(A), 1), (isbn(B), 1)]);
}

#[test]
fn remove_drops_whole_line_and_keeps_order() {
    let mut cart = Cart::new();
    cart.add(isbn(A), 2).unwrap();
    cart.add(isbn(B), 3).unwrap();
    cart.add(isbn(C), 4).unwrap();

    assert_eq!(cart.remove(&isbn(B)), Some(3));
    assert_eq!(cart.item_count(), 6);
    let order: Vec<Isbn> = cart.lines().map(|(i, _)| *i).collect();
    assert_eq!(order, [isbn(A), isbn(C)]);

    assert_eq!(cart.remove(&isbn(B)), None);
    assert_eq!(cart.item_count(), 6);
}

#[test]
fn removed_isbn_readded_goes_to_the_end() {
    let mut cart = Cart::new();
    cart.add(isbn(A), 1).unwrap();
    cart.add(isbn(B), 1).unwrap();
    cart.remove(&isbn(A));
    cart.add(isbn(A), 2).unwrap();

    let order: Vec<Isbn> = cart.lines().map(|(i, _)| *i).collect();
    assert_eq!(order, [isbn(B), isbn(A)]);
    assert_eq!(cart.quantity(&isbn(A)), 2);
}

#[test]
fn subtotal_is_price_times_quantity() {
    let mut cart = Cart::new();
    cart.add(isbn(A), 2).unwrap(); // 2 * 1000
    cart.add(isbn(B), 3).unwrap(); // 3 * 250
    cart.add(isbn(C), 5).unwrap(); // 5 * 3
    assert_eq!(cart.subtotal_cents(&catalog()).unwrap(), 2_765);
}

#[test]
fn subtotal_names_missing_isbn() {
    let unknown = isbn("9781593278281");
    let mut cart = Cart::new();
    cart.add(isbn(A), 1).unwrap();
    cart.add(unknown, 1).unwrap();

    let err = cart.subtotal_cents(&catalog()).unwrap_err();
    assert!(err.is_missing());
    assert!(!err.is_overflow());
    assert_eq!(err.missing_isbn(), Some(&unknown));
    assert!(err.to_string().contains("9781593278281"));
}

#[test]
fn subtotal_reports_first_missing_isbn_in_line_order() {
    let first = isbn("9781593278281");
    let second = isbn("9780596520687");
    let mut cart = Cart::new();
    cart.add(first, 1).unwrap();
    cart.add(second, 1).unwrap();

    let err = cart.subtotal_cents(&catalog()).unwrap_err();
    assert_eq!(err.missing_isbn(), Some(&first));
}

#[test]
fn subtotal_overflow_is_an_error() {
    let mut catalog = Catalog::new();
    catalog
        .add(isbn(A), "Pricey", "Ann", u64::MAX / 2 + 1)
        .unwrap();
    let mut cart = Cart::new();
    cart.add(isbn(A), 2).unwrap();

    let err = cart.subtotal_cents(&catalog).unwrap_err();
    assert!(err.is_overflow());
    assert_eq!(err.missing_isbn(), None);
}

#[test]
fn missing_isbn_reported_even_after_overflow() {
    let unknown = isbn("9781593278281");
    let mut catalog = Catalog::new();
    catalog.add(isbn(A), "Pricey", "Ann", u64::MAX).unwrap();
    let mut cart = Cart::new();
    cart.add(isbn(A), 2).unwrap();
    cart.add(unknown, 1).unwrap();

    let err = cart.subtotal_cents(&catalog).unwrap_err();
    assert_eq!(err.missing_isbn(), Some(&unknown));
}

#[test]
fn total_copies_cannot_exceed_u32_max() {
    let mut cart = Cart::new();
    cart.add(isbn(A), u32::MAX - 1).unwrap();
    cart.add(isbn(B), 1).unwrap();
    assert_eq!(cart.item_count(), u32::MAX);

    let err = cart.add(isbn(C), 1).unwrap_err();
    assert_eq!(err.isbn(), &isbn(C));
    assert_eq!(err.requested(), 1);

    // The failed add left the cart unchanged.
    assert_eq!(cart.item_count(), u32::MAX);
    assert_eq!(cart.quantity(&isbn(C)), 0);
    assert_eq!(cart.lines().len(), 2);

    // Removing frees capacity again.
    cart.remove(&isbn(B));
    cart.add(isbn(C), 1).unwrap();
    assert_eq!(cart.item_count(), u32::MAX);
}
