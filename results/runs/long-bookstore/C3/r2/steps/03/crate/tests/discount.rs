//! Tests for discounts and the price calculator.

use bookshop::{AuthorDiscount, BulkDiscount, Cart, Catalog, Discount, Isbn, PriceCalculator};

fn isbn(text: &str) -> Isbn {
    Isbn::parse(text).unwrap()
}

const ANN_1: &str = "9780306406157";
const ANN_2: &str = "9781861972712";
const BOB: &str = "9780140449136";
const UNLISTED: &str = "9791090636071";

fn catalog() -> Catalog {
    let mut catalog = Catalog::new();
    catalog.add(isbn(ANN_1), "Signals", "Ann", 1_999).unwrap();
    catalog.add(isbn(ANN_2), "Noise", "Ann", 1_001).unwrap();
    catalog.add(isbn(BOB), "Static", "Bob", 4_000).unwrap();
    catalog
}

fn cart(items: &[(&str, u32)]) -> Cart {
    let mut cart = Cart::new();
    for &(text, quantity) in items {
        cart.add(isbn(text), quantity);
    }
    cart
}

/// User-defined discount: a fixed number of cents off every cart containing a given book.
struct Coupon {
    isbn: Isbn,
    off_cents: u64,
}

impl Discount for Coupon {
    fn amount_cents(&self, cart: &Cart, _catalog: &Catalog) -> u64 {
        if cart.quantity(&self.isbn) > 0 {
            self.off_cents
        } else {
            0
        }
    }
}

#[test]
fn author_discount_covers_only_that_authors_copies() {
    let catalog = catalog();
    let cart = cart(&[(ANN_1, 2), (BOB, 1), (ANN_2, 1)]);
    // Ann's copies: 2 * 1_999 + 1_001 = 4_999; 10% = 499.9 -> 499.
    assert_eq!(
        AuthorDiscount::new("Ann", 10).amount_cents(&cart, &catalog),
        499
    );
    assert_eq!(
        AuthorDiscount::new("Bob", 10).amount_cents(&cart, &catalog),
        400
    );
}

#[test]
fn author_discount_without_matching_books_is_zero() {
    let catalog = catalog();
    let cart = cart(&[(BOB, 3)]);
    assert_eq!(
        AuthorDiscount::new("Ann", 50).amount_cents(&cart, &catalog),
        0
    );
    assert_eq!(
        AuthorDiscount::new("bob", 50).amount_cents(&cart, &catalog),
        0
    );
}

#[test]
fn author_discount_ignores_unlisted_isbns() {
    let catalog = catalog();
    let cart = cart(&[(ANN_1, 1), (UNLISTED, 5)]);
    assert_eq!(
        AuthorDiscount::new("Ann", 100).amount_cents(&cart, &catalog),
        1_999
    );
}

#[test]
fn bulk_discount_applies_at_threshold() {
    let catalog = catalog();
    let discount = BulkDiscount::new(4, 15);
    let mut cart = cart(&[(ANN_1, 2), (BOB, 1)]);
    assert_eq!(discount.amount_cents(&cart, &catalog), 0);
    cart.add(isbn(ANN_2), 1);
    // Subtotal 2 * 1_999 + 4_000 + 1_001 = 8_999; 15% = 1_349.85 -> 1_349.
    assert_eq!(discount.amount_cents(&cart, &catalog), 1_349);
}

#[test]
fn bulk_discount_is_zero_when_subtotal_fails() {
    let catalog = catalog();
    let cart = cart(&[(ANN_1, 5), (UNLISTED, 1)]);
    assert_eq!(BulkDiscount::new(1, 50).amount_cents(&cart, &catalog), 0);
}

#[test]
fn percent_bounds() {
    let catalog = catalog();
    let cart = cart(&[(BOB, 1)]);
    assert_eq!(BulkDiscount::new(0, 0).amount_cents(&cart, &catalog), 0);
    assert_eq!(
        BulkDiscount::new(0, 100).amount_cents(&cart, &catalog),
        4_000
    );
}

#[test]
#[should_panic(expected = "at most 100")]
fn author_percent_over_100_panics() {
    let _ = AuthorDiscount::new("Ann", 101);
}

#[test]
#[should_panic(expected = "at most 100")]
fn bulk_percent_over_100_panics() {
    let _ = BulkDiscount::new(1, 101);
}

#[test]
fn rounding_does_not_overflow_for_huge_prices() {
    let mut catalog = Catalog::new();
    catalog.add(isbn(ANN_1), "Pricey", "Ann", u64::MAX).unwrap();
    let cart = cart(&[(ANN_1, 1)]);
    assert_eq!(
        AuthorDiscount::new("Ann", 50).amount_cents(&cart, &catalog),
        u64::MAX / 2
    );
    assert_eq!(
        BulkDiscount::new(1, 100).amount_cents(&cart, &catalog),
        u64::MAX
    );
}

#[test]
fn total_without_discounts_is_subtotal() {
    let catalog = catalog();
    let cart = cart(&[(ANN_1, 2), (BOB, 1)]);
    let calculator = PriceCalculator::new();
    assert_eq!(calculator.total_cents(&cart, &catalog).unwrap(), 7_998);
    assert_eq!(calculator.discount_cents(&cart, &catalog).unwrap(), 0);
}

#[test]
fn only_the_largest_discount_applies() {
    let catalog = catalog();
    let cart = cart(&[(ANN_1, 2), (BOB, 1)]); // subtotal 7_998, 3 copies
    let mut calculator = PriceCalculator::new();
    calculator.add_discount(AuthorDiscount::new("Ann", 10)); // 399
    calculator.add_discount(BulkDiscount::new(3, 5)); // 399.9 -> 399
    calculator.add_discount(AuthorDiscount::new("Bob", 20)); // 800
    calculator.add_discount(BulkDiscount::new(10, 50)); // not applicable
    assert_eq!(calculator.discount_cents(&cart, &catalog).unwrap(), 800);
    assert_eq!(calculator.total_cents(&cart, &catalog).unwrap(), 7_198);
}

#[test]
fn user_defined_discount_competes_with_built_ins() {
    let catalog = catalog();
    let mut calculator = PriceCalculator::new();
    calculator.add_discount(BulkDiscount::new(2, 10));
    calculator.add_discount(Coupon {
        isbn: isbn(ANN_2),
        off_cents: 500,
    });

    // Coupon (500) beats bulk (10% of 3_000 = 300).
    let with_coupon_book = cart(&[(ANN_1, 1), (ANN_2, 1)]);
    assert_eq!(
        calculator.total_cents(&with_coupon_book, &catalog).unwrap(),
        2_500
    );

    // Coupon does not apply; bulk (10% of 8_000 = 800) does.
    let without = cart(&[(BOB, 2)]);
    assert_eq!(calculator.total_cents(&without, &catalog).unwrap(), 7_200);
}

#[test]
fn discount_is_capped_at_subtotal() {
    let catalog = catalog();
    let mut calculator = PriceCalculator::new();
    calculator.add_discount(Coupon {
        isbn: isbn(ANN_2),
        off_cents: 1_000_000,
    });
    let cart = cart(&[(ANN_2, 1)]);
    assert_eq!(calculator.discount_cents(&cart, &catalog).unwrap(), 1_001);
    assert_eq!(calculator.total_cents(&cart, &catalog).unwrap(), 0);
}

#[test]
fn subtotal_errors_propagate() {
    let catalog = catalog();
    let mut calculator = PriceCalculator::new();
    calculator.add_discount(BulkDiscount::new(1, 10));
    let cart = cart(&[(ANN_1, 1), (UNLISTED, 1)]);
    let err = calculator.total_cents(&cart, &catalog).unwrap_err();
    assert_eq!(err.missing(), [isbn(UNLISTED)]);
}

#[test]
fn empty_cart_totals_zero() {
    let mut calculator = PriceCalculator::new();
    calculator.add_discount(BulkDiscount::new(0, 50));
    assert_eq!(calculator.total_cents(&Cart::new(), &catalog()).unwrap(), 0);
}

#[test]
fn calculator_can_be_shared_across_threads() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<PriceCalculator>();
}
