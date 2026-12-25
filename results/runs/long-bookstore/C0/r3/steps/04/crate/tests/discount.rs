use bookshop::{
    AuthorDiscount, BulkDiscount, Cart, Catalog, Discount, InvalidPercent, Isbn, PriceCalculator,
    SubtotalError,
};

fn isbn(s: &str) -> Isbn {
    Isbn::parse(s).unwrap()
}

const ODYSSEY: &str = "9780140449136"; // Homer, 1299
const ILIAD: &str = "9780306406157"; // Homer, 999
const RUST: &str = "9781492052593"; // Jim Blandy, 4999
const UNKNOWN: &str = "9790000000001";

fn catalog() -> Catalog {
    let mut catalog = Catalog::new();
    catalog
        .add(isbn(ODYSSEY), "The Odyssey", "Homer", 1299)
        .unwrap();
    catalog.add(isbn(ILIAD), "The Iliad", "Homer", 999).unwrap();
    catalog
        .add(isbn(RUST), "Programming Rust", "Jim Blandy", 4999)
        .unwrap();
    catalog
}

fn cart(items: &[(&str, u32)]) -> Cart {
    let mut cart = Cart::new();
    for &(i, q) in items {
        cart.add(isbn(i), q).unwrap();
    }
    cart
}

#[test]
fn percent_above_100_is_rejected() {
    assert_eq!(AuthorDiscount::new("Homer", 101), Err(InvalidPercent(101)));
    assert_eq!(BulkDiscount::new(3, 255), Err(InvalidPercent(255)));
    assert!(AuthorDiscount::new("Homer", 100).is_ok());
    assert!(BulkDiscount::new(3, 0).is_ok());
}

#[test]
fn author_discount_applies_per_copy_rounded_down() {
    let d = AuthorDiscount::new("Homer", 10).unwrap();
    // 10% of 1299 = 129.9 -> 129 per copy; 10% of 999 = 99.9 -> 99 per copy.
    let c = cart(&[(ODYSSEY, 2), (ILIAD, 1), (RUST, 1)]);
    assert_eq!(d.amount_cents(&c, &catalog()), 2 * 129 + 99);
}

#[test]
fn author_discount_is_zero_without_matching_books() {
    let d = AuthorDiscount::new("homer", 50).unwrap(); // case-sensitive
    let c = cart(&[(ODYSSEY, 1), (RUST, 1)]);
    assert_eq!(d.amount_cents(&c, &catalog()), 0);
    assert_eq!(d.amount_cents(&Cart::new(), &catalog()), 0);
}

#[test]
fn bulk_discount_threshold_and_rounding() {
    let d = BulkDiscount::new(3, 15).unwrap();
    let c2 = cart(&[(ODYSSEY, 1), (ILIAD, 1)]);
    assert_eq!(d.amount_cents(&c2, &catalog()), 0);

    // Exactly at the threshold: 1299 + 999 + 4999 = 7297; 15% = 1094.55 -> 1094.
    let c3 = cart(&[(ODYSSEY, 1), (ILIAD, 1), (RUST, 1)]);
    assert_eq!(d.amount_cents(&c3, &catalog()), 1094);

    // Threshold counts copies, not lines.
    let one_line = cart(&[(ILIAD, 3)]);
    assert_eq!(d.amount_cents(&one_line, &catalog()), 2997 * 15 / 100);
}

#[test]
fn calculator_without_discounts_charges_subtotal() {
    let calc = PriceCalculator::new();
    let c = cart(&[(ODYSSEY, 2)]);
    assert_eq!(calc.total_cents(&c, &catalog()), Ok(2598));
    assert_eq!(calc.discount_cents(&c, &catalog()), Ok(0));
    assert_eq!(calc.total_cents(&Cart::new(), &catalog()), Ok(0));
}

#[test]
fn calculator_applies_only_the_largest_discount() {
    let mut calc = PriceCalculator::new();
    calc.add_discount(AuthorDiscount::new("Homer", 50).unwrap());
    calc.add_discount(BulkDiscount::new(3, 10).unwrap());

    // Subtotal 1299 + 999 + 4999 = 7297.
    // Author: 649 + 499 = 1148. Bulk: 729. Largest wins, no stacking.
    let c = cart(&[(ODYSSEY, 1), (ILIAD, 1), (RUST, 1)]);
    assert_eq!(calc.discount_cents(&c, &catalog()), Ok(1148));
    assert_eq!(calc.total_cents(&c, &catalog()), Ok(7297 - 1148));

    // Mostly Rust books: bulk now beats author.
    // Subtotal 1299 + 3 * 4999 = 16296. Author: 649. Bulk: 1629.
    let c = cart(&[(ODYSSEY, 1), (RUST, 3)]);
    assert_eq!(calc.total_cents(&c, &catalog()), Ok(16296 - 1629));
}

#[test]
fn calculator_reports_unknown_isbn() {
    let mut calc = PriceCalculator::new();
    calc.add_discount(BulkDiscount::new(1, 10).unwrap());
    let c = cart(&[(ODYSSEY, 1), (UNKNOWN, 1)]);
    assert_eq!(
        calc.total_cents(&c, &catalog()),
        Err(SubtotalError::UnknownIsbn(isbn(UNKNOWN)))
    );
}

/// A discount type defined outside the library: a fixed amount off once the
/// subtotal reaches a threshold.
struct SpendAndSave {
    threshold_cents: u64,
    off_cents: u64,
}

impl Discount for SpendAndSave {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        match cart.subtotal_cents(catalog) {
            Ok(subtotal) if subtotal >= self.threshold_cents => self.off_cents,
            _ => 0,
        }
    }
}

#[test]
fn user_defined_discount_competes_with_built_ins() {
    let mut calc = PriceCalculator::new();
    calc.add_discount(BulkDiscount::new(2, 10).unwrap());
    calc.add_discount(SpendAndSave {
        threshold_cents: 5000,
        off_cents: 1000,
    });

    // Subtotal 1299 + 4999 = 6298. Bulk: 629. SpendAndSave: 1000 wins.
    let c = cart(&[(ODYSSEY, 1), (RUST, 1)]);
    assert_eq!(calc.total_cents(&c, &catalog()), Ok(5298));

    // Below threshold: subtotal 2298, bulk 229 is the only applicable one.
    let c = cart(&[(ODYSSEY, 1), (ILIAD, 1)]);
    assert_eq!(calc.total_cents(&c, &catalog()), Ok(2298 - 229));
}

#[test]
fn discount_larger_than_subtotal_gives_zero_total() {
    let mut calc = PriceCalculator::new();
    calc.add_discount(SpendAndSave {
        threshold_cents: 0,
        off_cents: 1_000_000,
    });
    let c = cart(&[(ILIAD, 1)]);
    assert_eq!(calc.total_cents(&c, &catalog()), Ok(0));
    assert_eq!(calc.discount_cents(&c, &catalog()), Ok(999));
}

#[test]
fn hundred_percent_discount_is_free() {
    let mut calc = PriceCalculator::new();
    calc.add_discount(AuthorDiscount::new("Jim Blandy", 100).unwrap());
    assert_eq!(calc.total_cents(&cart(&[(RUST, 2)]), &catalog()), Ok(0));
}

#[test]
fn calculator_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<PriceCalculator>();
}
