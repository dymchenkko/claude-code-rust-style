//! Tests for discounts and the price calculator.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bookshop::{AuthorDiscount, BulkDiscount, Cart, Catalog, Discount, Isbn, PriceCalculator};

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

/// Ada wrote `a` (1000 cents) and `c` (335 cents); Bob wrote `b` (2000 cents).
fn catalog() -> Catalog {
    let mut catalog = Catalog::new();
    catalog.add(a(), "A", "Ada", 1_000).unwrap();
    catalog.add(b(), "B", "Bob", 2_000).unwrap();
    catalog.add(c(), "C", "Ada", 335).unwrap();
    catalog
}

fn cart(items: &[(Isbn, u32)]) -> Cart {
    let mut cart = Cart::new();
    for &(isbn, quantity) in items {
        cart.add(isbn, quantity).unwrap();
    }
    cart
}

// --- AuthorDiscount ---

#[test]
fn author_discount_covers_only_that_authors_copies() {
    let cart = cart(&[(a(), 2), (b(), 1), (c(), 1)]);
    // Ada's copies: 2 * 1_000 + 335 = 2_335; 10% = 233.5 -> 233.
    assert_eq!(
        AuthorDiscount::new("Ada", 10).discount_cents(&cart, &catalog()),
        233
    );
    assert_eq!(
        AuthorDiscount::new("Bob", 10).discount_cents(&cart, &catalog()),
        200
    );
}

#[test]
fn author_discount_rounds_down() {
    // 3 * 335 = 1_005; 15% = 150.75 -> 150.
    let cart = cart(&[(c(), 3)]);
    assert_eq!(
        AuthorDiscount::new("Ada", 15).discount_cents(&cart, &catalog()),
        150
    );
}

#[test]
fn author_discount_is_zero_without_matching_books() {
    let cart = cart(&[(b(), 4)]);
    assert_eq!(
        AuthorDiscount::new("Ada", 50).discount_cents(&cart, &catalog()),
        0
    );
    assert_eq!(
        AuthorDiscount::new("ada", 50).discount_cents(&cart_of_a(), &catalog()),
        0
    );
}

fn cart_of_a() -> Cart {
    cart(&[(a(), 1)])
}

#[test]
fn author_discount_ignores_books_missing_from_catalog() {
    let unknown = isbn("9781402894626");
    let cart = cart(&[(a(), 1), (unknown, 5)]);
    assert_eq!(
        AuthorDiscount::new("Ada", 50).discount_cents(&cart, &catalog()),
        500
    );
}

#[test]
fn hundred_percent_author_discount_is_the_full_price() {
    let cart = cart(&[(a(), 2), (c(), 1)]);
    assert_eq!(
        AuthorDiscount::new("Ada", 100).discount_cents(&cart, &catalog()),
        2_335
    );
}

#[test]
#[should_panic(expected = "at most 100")]
fn author_discount_rejects_percent_over_100() {
    let _ = AuthorDiscount::new("Ada", 101);
}

// --- BulkDiscount ---

#[test]
fn bulk_discount_applies_from_min_items() {
    let bulk = BulkDiscount::new(3, 10);
    let catalog = catalog();
    assert_eq!(
        bulk.discount_cents(&cart(&[(a(), 1), (b(), 1)]), &catalog),
        0
    );
    // 3 copies: 1_000 + 2_000 + 335 = 3_335; 10% = 333.5 -> 333.
    assert_eq!(
        bulk.discount_cents(&cart(&[(a(), 1), (b(), 1), (c(), 1)]), &catalog),
        333
    );
    // More than the minimum still applies: 4_335 -> 433.
    assert_eq!(
        bulk.discount_cents(&cart(&[(a(), 2), (b(), 1), (c(), 1)]), &catalog),
        433
    );
}

#[test]
fn bulk_discount_counts_copies_not_lines() {
    let bulk = BulkDiscount::new(3, 50);
    assert_eq!(bulk.discount_cents(&cart(&[(a(), 3)]), &catalog()), 1_500);
}

#[test]
fn bulk_discount_is_zero_when_subtotal_fails() {
    let unknown = isbn("9781402894626");
    let bulk = BulkDiscount::new(1, 50);
    assert_eq!(bulk.discount_cents(&cart(&[(unknown, 5)]), &catalog()), 0);
}

#[test]
#[should_panic(expected = "at most 100")]
fn bulk_discount_rejects_percent_over_100() {
    let _ = BulkDiscount::new(1, 200);
}

// --- PriceCalculator ---

#[test]
fn no_discounts_means_total_equals_subtotal() {
    let cart = cart(&[(a(), 2), (b(), 1)]);
    let calc = PriceCalculator::new();
    assert_eq!(calc.total_cents(&cart, &catalog()).unwrap(), 4_000);
    assert_eq!(calc.discount_cents(&cart, &catalog()).unwrap(), 0);
}

#[test]
fn largest_discount_wins_and_discounts_do_not_stack() {
    let cart = cart(&[(a(), 2), (b(), 1)]); // subtotal 4_000
    let mut calc = PriceCalculator::new();
    calc.add_discount(AuthorDiscount::new("Ada", 20)); // 400
    calc.add_discount(BulkDiscount::new(3, 15)); // 600
    calc.add_discount(AuthorDiscount::new("Bob", 25)); // 500

    assert_eq!(calc.discount_cents(&cart, &catalog()).unwrap(), 600);
    assert_eq!(calc.total_cents(&cart, &catalog()).unwrap(), 3_400);
}

#[test]
fn inapplicable_discounts_leave_total_unchanged() {
    let cart = cart(&[(b(), 1)]);
    let mut calc = PriceCalculator::new();
    calc.add_discount(AuthorDiscount::new("Ada", 50));
    calc.add_discount(BulkDiscount::new(10, 50));
    assert_eq!(calc.total_cents(&cart, &catalog()).unwrap(), 2_000);
}

#[test]
fn total_reports_unknown_isbn() {
    let unknown = isbn("9781402894626");
    let mut calc = PriceCalculator::new();
    calc.add_discount(BulkDiscount::new(0, 10));
    let err = calc
        .total_cents(&cart(&[(a(), 1), (unknown, 1)]), &catalog())
        .unwrap_err();
    assert_eq!(err.isbn(), Some(&unknown));
}

#[test]
fn empty_cart_totals_zero() {
    let mut calc = PriceCalculator::new();
    calc.add_discount(BulkDiscount::new(0, 50));
    assert_eq!(calc.total_cents(&Cart::new(), &catalog()).unwrap(), 0);
}

// --- User-defined discounts ---

/// Takes a fixed amount off every cart, whatever it contains.
struct FlatOff(u64);

impl Discount for FlatOff {
    fn discount_cents(&self, _cart: &Cart, _catalog: &Catalog) -> u64 {
        self.0
    }
}

/// Makes the cheapest copy free when the cart has at least `n` copies.
struct CheapestFree {
    n: u32,
}

impl Discount for CheapestFree {
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        if cart.item_count() < self.n {
            return 0;
        }
        cart.lines()
            .filter_map(|l| catalog.get(l.isbn()).map(bookshop::Book::price_cents))
            .min()
            .unwrap_or(0)
    }
}

#[test]
fn user_defined_discount_competes_with_built_ins() {
    let cart = cart(&[(a(), 1), (b(), 1), (c(), 1)]); // subtotal 3_335
    let mut calc = PriceCalculator::new();
    calc.add_discount(BulkDiscount::new(3, 5)); // 166
    calc.add_discount(CheapestFree { n: 3 }); // 335
    assert_eq!(calc.total_cents(&cart, &catalog()).unwrap(), 3_000);

    calc.add_discount(AuthorDiscount::new("Bob", 50)); // 1_000 beats the rest
    assert_eq!(calc.total_cents(&cart, &catalog()).unwrap(), 2_335);
}

#[test]
fn discount_larger_than_subtotal_gives_zero_total() {
    let cart = cart(&[(c(), 1)]); // 335
    let mut calc = PriceCalculator::new();
    calc.add_discount(FlatOff(10_000));
    assert_eq!(calc.total_cents(&cart, &catalog()).unwrap(), 0);
    assert_eq!(calc.discount_cents(&cart, &catalog()).unwrap(), 335);
}

/// Counts how often it is consulted, to check the calculator's behaviour.
struct Counting(Arc<AtomicUsize>);

impl Discount for Counting {
    fn discount_cents(&self, _cart: &Cart, _catalog: &Catalog) -> u64 {
        self.0.fetch_add(1, Ordering::Relaxed);
        0
    }
}

#[test]
fn discounts_are_not_consulted_when_subtotal_fails() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut calc = PriceCalculator::new();
    calc.add_discount(Counting(Arc::clone(&calls)));

    let unknown = isbn("9781402894626");
    calc.total_cents(&cart(&[(unknown, 1)]), &catalog())
        .unwrap_err();
    assert_eq!(calls.load(Ordering::Relaxed), 0);

    calc.total_cents(&cart(&[(a(), 1)]), &catalog()).unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 1);
}

#[test]
fn calculator_is_send_sync_and_clones_share_discounts() {
    fn assert_send_sync<T: Send + Sync>(_: &T) {}

    let mut calc = PriceCalculator::new();
    calc.add_discount(FlatOff(100));
    let copy = calc.clone();
    assert_send_sync(&copy);

    let cart = cart(&[(a(), 1)]);
    assert_eq!(copy.total_cents(&cart, &catalog()).unwrap(), 900);
}
