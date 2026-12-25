//! Tests for discounts and the price calculator.

use bookshop::{AuthorDiscount, BulkDiscount, Cart, Catalog, Discount, Isbn, PriceCalculator};

fn isbn(text: &str) -> Isbn {
    Isbn::parse(text).unwrap()
}

const ANN_1: &str = "9780306406157";
const ANN_2: &str = "9780262033848";
const BOB: &str = "9780131103627";

fn catalog() -> Catalog {
    let mut catalog = Catalog::new();
    catalog.add(isbn(ANN_1), "One", "Ann", 999).unwrap();
    catalog.add(isbn(ANN_2), "Two", "Ann", 2_000).unwrap();
    catalog.add(isbn(BOB), "Three", "Bob", 1_000).unwrap();
    catalog
}

fn cart(items: &[(&str, u32)]) -> Cart {
    let mut cart = Cart::new();
    for &(text, quantity) in items {
        cart.add(isbn(text), quantity).unwrap();
    }
    cart
}

// --- AuthorDiscount ---

#[test]
fn author_discount_covers_every_copy_by_that_author_only() {
    let cart = cart(&[(ANN_2, 2), (BOB, 5)]);
    // 10% of 2000 = 200 per copy, 2 copies; Bob's books are not discounted.
    assert_eq!(
        AuthorDiscount::new("Ann", 10).amount_cents(&cart, &catalog()),
        400
    );
}

#[test]
fn author_discount_rounds_down_per_copy() {
    let cart = cart(&[(ANN_1, 3)]);
    // 15% of 999 = 149.85 -> 149 per copy. Rounding the line total instead
    // would give floor(449.55) = 449.
    assert_eq!(
        AuthorDiscount::new("Ann", 15).amount_cents(&cart, &catalog()),
        447
    );
}

#[test]
fn author_discount_matches_author_exactly() {
    let cart = cart(&[(ANN_2, 1)]);
    assert_eq!(
        AuthorDiscount::new("ann", 50).amount_cents(&cart, &catalog()),
        0
    );
    assert_eq!(
        AuthorDiscount::new("Nobody", 50).amount_cents(&cart, &catalog()),
        0
    );
}

#[test]
fn author_discount_ignores_books_missing_from_catalog() {
    let mut cart = cart(&[(ANN_2, 1)]);
    cart.add(isbn("9781593278281"), 1).unwrap();
    assert_eq!(
        AuthorDiscount::new("Ann", 50).amount_cents(&cart, &catalog()),
        1_000
    );
}

#[test]
fn author_discount_of_100_percent_is_free() {
    let cart = cart(&[(ANN_1, 2), (ANN_2, 1)]);
    assert_eq!(
        AuthorDiscount::new("Ann", 100).amount_cents(&cart, &catalog()),
        3_998
    );
}

// --- BulkDiscount ---

#[test]
fn bulk_discount_applies_at_threshold() {
    let catalog = catalog();
    let discount = BulkDiscount::new(4, 10);

    let below = cart(&[(BOB, 2), (ANN_2, 1)]);
    assert_eq!(discount.amount_cents(&below, &catalog), 0);

    let at = cart(&[(BOB, 2), (ANN_2, 2)]);
    // 10% of (2*1000 + 2*2000) = 600
    assert_eq!(discount.amount_cents(&at, &catalog), 600);
}

#[test]
fn bulk_discount_rounds_down() {
    // 3 * 999 = 2997; 10% = 299.7 -> 299
    let cart = cart(&[(ANN_1, 3)]);
    assert_eq!(
        BulkDiscount::new(1, 10).amount_cents(&cart, &catalog()),
        299
    );
}

#[test]
fn bulk_discount_with_zero_minimum_applies_to_empty_cart_as_zero() {
    assert_eq!(
        BulkDiscount::new(0, 50).amount_cents(&Cart::new(), &catalog()),
        0
    );
}

// --- Percent validation ---

#[test]
fn percent_over_100_is_rejected_by_try_new() {
    let err = AuthorDiscount::try_new("Ann", 101).unwrap_err();
    assert_eq!(err.percent(), 101);
    assert!(err.to_string().contains("101"));
    assert_eq!(BulkDiscount::try_new(1, 255).unwrap_err().percent(), 255);

    assert_eq!(AuthorDiscount::try_new("Ann", 100).unwrap().percent(), 100);
    assert_eq!(BulkDiscount::try_new(3, 0).unwrap().min_items(), 3);
}

#[test]
#[should_panic(expected = "at most 100")]
fn author_new_panics_on_percent_over_100() {
    let _ = AuthorDiscount::new("Ann", 101);
}

#[test]
#[should_panic(expected = "at most 100")]
fn bulk_new_panics_on_percent_over_100() {
    let _ = BulkDiscount::new(1, 101);
}

// --- PriceCalculator ---

#[test]
fn calculator_without_discounts_charges_subtotal() {
    let cart = cart(&[(ANN_1, 1), (BOB, 2)]);
    let calculator = PriceCalculator::new();
    assert_eq!(calculator.total_cents(&cart, &catalog()).unwrap(), 2_999);
    assert_eq!(calculator.discount_cents(&cart, &catalog()).unwrap(), 0);
}

#[test]
fn calculator_applies_only_the_largest_discount() {
    let cart = cart(&[(ANN_2, 2), (BOB, 3)]); // subtotal 7000
    let catalog = catalog();

    let mut calculator = PriceCalculator::new();
    calculator.add_discount(AuthorDiscount::new("Ann", 20)); // 800
    calculator.add_discount(BulkDiscount::new(5, 10)); // 700
    calculator.add_discount(AuthorDiscount::new("Bob", 5)); // 150

    assert_eq!(calculator.discount_cents(&cart, &catalog).unwrap(), 800);
    assert_eq!(calculator.total_cents(&cart, &catalog).unwrap(), 6_200);
}

#[test]
fn registration_order_does_not_matter() {
    let cart = cart(&[(ANN_2, 2), (BOB, 3)]);
    let catalog = catalog();

    let mut forward = PriceCalculator::new();
    forward.add_discount(BulkDiscount::new(5, 10));
    forward.add_discount(AuthorDiscount::new("Ann", 20));

    let mut backward = PriceCalculator::new();
    backward.add_discount(AuthorDiscount::new("Ann", 20));
    backward.add_discount(BulkDiscount::new(5, 10));

    assert_eq!(
        forward.total_cents(&cart, &catalog).unwrap(),
        backward.total_cents(&cart, &catalog).unwrap()
    );
}

#[test]
fn calculator_reports_missing_isbn() {
    let unknown = isbn("9781593278281");
    let mut cart = cart(&[(ANN_1, 1)]);
    cart.add(unknown, 1).unwrap();

    let mut calculator = PriceCalculator::new();
    calculator.add_discount(BulkDiscount::new(0, 10));

    let err = calculator.total_cents(&cart, &catalog()).unwrap_err();
    assert_eq!(err.missing_isbn(), Some(&unknown));
    let err = calculator.discount_cents(&cart, &catalog()).unwrap_err();
    assert_eq!(err.missing_isbn(), Some(&unknown));
}

// --- User-defined discounts ---

/// Takes a fixed amount off carts containing a specific book.
struct VoucherFor {
    isbn: Isbn,
    cents: u64,
}

impl Discount for VoucherFor {
    fn amount_cents(&self, cart: &Cart, _catalog: &Catalog) -> u64 {
        if cart.quantity(&self.isbn) > 0 {
            self.cents
        } else {
            0
        }
    }
}

#[test]
fn user_defined_discount_competes_with_built_ins() {
    let catalog = catalog();
    let mut calculator = PriceCalculator::new();
    calculator.add_discount(AuthorDiscount::new("Ann", 10));
    calculator.add_discount(VoucherFor {
        isbn: isbn(BOB),
        cents: 750,
    });

    // Voucher applies and beats the 10% author discount (200).
    let with_bob = cart(&[(ANN_2, 1), (BOB, 1)]);
    assert_eq!(calculator.total_cents(&with_bob, &catalog).unwrap(), 2_250);

    // Without Bob's book the voucher is worth 0, so the author discount wins.
    let without_bob = cart(&[(ANN_2, 1)]);
    assert_eq!(
        calculator.total_cents(&without_bob, &catalog).unwrap(),
        1_800
    );
}

#[test]
fn discount_larger_than_subtotal_is_capped() {
    let mut calculator = PriceCalculator::new();
    calculator.add_discount(VoucherFor {
        isbn: isbn(BOB),
        cents: u64::MAX,
    });

    let cart = cart(&[(BOB, 2)]);
    assert_eq!(calculator.discount_cents(&cart, &catalog()).unwrap(), 2_000);
    assert_eq!(calculator.total_cents(&cart, &catalog()).unwrap(), 0);
}

#[test]
fn calculator_is_shareable_between_threads() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<PriceCalculator>();
}
